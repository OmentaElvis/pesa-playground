import { writable } from 'svelte/store';
import { isApiReady, provideListen, type Listen, type ListenerFn } from '$lib/api';
import type {
	ApiLog,
	AppSettings,
	B2bExpressPromptResolvedPayload,
	Business,
	PendingB2bExpressPrompt,
	PendingStkPrompt,
	ProjectSummary,
	SandboxStatusPayload,
	Status,
	StkPromptResolvedPayload,
	StkpushEvent,
	User
} from '$lib/generated/contract';
import { connectionStore } from '$lib/stores/connectionStore';
import { settings } from '$lib/stores/settings';
import { applySandboxStatus, hydrateSandboxes } from '$lib/stores/sandboxStatus';
import { apiLogStore } from '$lib/stores/apiLogStore';
import { pendingStkPrompts } from '$lib/stores/pendingStkPrompts';
import { pendingB2bExpressPrompts } from '$lib/stores/pendingB2bExpressPrompts';

export interface RuntimeEventEnvelope {
	event: string;
	payload: unknown;
	version: number;
	seq?: number;
	emitted_at?: string;
}

export interface RuntimeSnapshot {
	cursor: number;
	settings: AppSettings;
	businesses: Business[];
	projects: ProjectSummary[];
	users: User[];
	sandboxes: Status[];
	pending_stk_prompts: PendingStkPrompt[];
	pending_b2b_express_prompts: PendingB2bExpressPrompt[];
	api_logs: ApiLog[];
}

export interface RuntimeStreamHandlers {
	onOpen(): void;
	onEvent(event: RuntimeEventEnvelope): void;
	onClose(): void;
}

export interface RuntimeSubscription {
	close(): void | Promise<void>;
}

export interface RuntimeTransport {
	snapshot(): Promise<RuntimeSnapshot>;
	connect(cursor: number, handlers: RuntimeStreamHandlers): Promise<RuntimeSubscription>;
}

export const runtimeSnapshot = writable<RuntimeSnapshot | null>(null);

const listeners = new Map<string, Set<ListenerFn>>();
let provided = false;
let started = false;
let hydrated = false;
let resyncing = false;
let cursor = 0;
let generation = 0;
let retryCount = 0;
let retryTimer: ReturnType<typeof setTimeout> | null = null;
let activeTransport: RuntimeTransport | null = null;
let activeSubscription: RuntimeSubscription | null = null;
let readyResolved = false;
let resolveReady: () => void = () => {};
const readyPromise = new Promise<void>((resolve) => {
	resolveReady = resolve;
});

const runtimeListen: Listen = async (event, handler) => {
	const entries = listeners.get(event) ?? new Set<ListenerFn>();
	entries.add(handler);
	listeners.set(event, entries);

	return () => {
		entries.delete(handler);
		if (entries.size === 0) {
			listeners.delete(event);
		}
	};
};

function hydrateSnapshot(snapshot: RuntimeSnapshot) {
	runtimeSnapshot.set(snapshot);
	settings.update(() => snapshot.settings);
	hydrateSandboxes(snapshot.sandboxes, snapshot.projects);
	apiLogStore.hydrate(snapshot.api_logs);
	pendingStkPrompts.hydrate(snapshot.pending_stk_prompts);
	pendingB2bExpressPrompts.hydrate(snapshot.pending_b2b_express_prompts);
}

function dispatchEvent(event: RuntimeEventEnvelope) {
	if (event.event === 'stk_push') {
		pendingStkPrompts.upsert(event.payload as StkpushEvent, event.emitted_at);
	} else if (event.event === 'stk_push_resolved') {
		pendingStkPrompts.remove((event.payload as StkPromptResolvedPayload).checkout_id);
	} else if (event.event === 'b2b_express_prompt') {
		pendingB2bExpressPrompts.upsert(event.payload as PendingB2bExpressPrompt);
	} else if (event.event === 'b2b_express_prompt_resolved') {
		pendingB2bExpressPrompts.remove(
			(event.payload as B2bExpressPromptResolvedPayload).request_ref_id
		);
	} else if (event.event === 'sandbox_status') {
		applySandboxStatus(event.payload as SandboxStatusPayload);
	}
	for (const key of [event.event, '*']) {
		const entries = listeners.get(key);
		if (!entries) continue;
		for (const handler of [...entries]) {
			try {
				handler(event);
			} catch (error) {
				console.error(`[runtime] listener for '${event.event}' failed:`, error);
			}
		}
	}
}

async function loadSnapshot(transport: RuntimeTransport) {
	const snapshot = await transport.snapshot();
	hydrateSnapshot(snapshot);
	cursor = snapshot.cursor;
	hydrated = true;
	if (!readyResolved) {
		readyResolved = true;
		resolveReady();
		isApiReady.set(true);
	}
}

function scheduleReconnect() {
	if (retryTimer) return;
	const delay = Math.min(1000 * 2 ** retryCount, 30000);
	retryCount += 1;
	console.log(`[runtime] attempting reconnect in ${delay / 1000} seconds...`);
	retryTimer = setTimeout(() => {
		retryTimer = null;
		void reconnect();
	}, delay);
}

function handleDisconnect(gen: number) {
	if (gen !== generation) return;
	const subscription = activeSubscription;
	activeSubscription = null;
	if (subscription) {
		void Promise.resolve(subscription.close()).catch(() => {});
	}
	connectionStore.setStatus('disconnected');
	scheduleReconnect();
}

async function resync(transport: RuntimeTransport, reason: string) {
	if (resyncing) return;
	resyncing = true;
	console.warn(`[runtime] resynchronizing from snapshot: ${reason}`);
	generation += 1;
	const subscription = activeSubscription;
	activeSubscription = null;
	if (subscription) {
		try {
			await subscription.close();
		} catch {
			// Ignore cleanup failures while replacing the stream.
		}
	}
	connectionStore.setStatus('connecting');
	try {
		await loadSnapshot(transport);
		await connect(transport);
	} catch (error) {
		console.error('[runtime] snapshot resync failed:', error);
		connectionStore.setStatus('disconnected');
		scheduleReconnect();
	} finally {
		resyncing = false;
	}
}

function handleEvent(gen: number, transport: RuntimeTransport, event: RuntimeEventEnvelope) {
	if (gen !== generation) return;
	if (event.seq !== undefined) {
		if (event.seq <= cursor) {
			if (event.seq < cursor) {
				void resync(transport, 'runtime event cursor moved backwards');
			}
			return;
		}
		if (event.seq > cursor + 1) {
			void resync(transport, 'runtime event cursor gap detected');
			return;
		}
		cursor = event.seq;
	}
	dispatchEvent(event);
}

async function connect(transport: RuntimeTransport) {
	const gen = ++generation;
	try {
		const subscription = await transport.connect(cursor, {
			onOpen: () => {
				if (gen !== generation) return;
				retryCount = 0;
				connectionStore.setStatus('connected');
			},
			onEvent: (event) => handleEvent(gen, transport, event),
			onClose: () => handleDisconnect(gen)
		});
		if (gen !== generation) {
			await subscription.close();
			return;
		}
		activeSubscription = subscription;
	} catch (error) {
		if (gen !== generation) return;
		console.error('[runtime] event connection failed:', error);
		handleDisconnect(gen);
	}
}

async function reconnect() {
	const transport = activeTransport;
	if (!transport) return;
	connectionStore.setStatus('connecting');
	if (!hydrated) {
		try {
			await loadSnapshot(transport);
		} catch (error) {
			console.error('[runtime] snapshot hydration failed:', error);
			connectionStore.setStatus('disconnected');
			scheduleReconnect();
			return;
		}
	}
	await connect(transport);
}

async function bootstrap(transport: RuntimeTransport) {
	connectionStore.setStatus('connecting');
	try {
		await loadSnapshot(transport);
		await connect(transport);
	} catch (error) {
		console.error('[runtime] initial snapshot hydration failed:', error);
		connectionStore.setStatus('disconnected');
		scheduleReconnect();
	}
}

export function startRuntimeSync(transport: RuntimeTransport): Promise<void> {
	if (started) return readyPromise;
	started = true;
	activeTransport = transport;
	if (!provided) {
		provided = true;
		provideListen(runtimeListen);
	}
	void bootstrap(transport);
	return readyPromise;
}

export function waitForRuntimeReady(): Promise<void> {
	return readyPromise;
}
