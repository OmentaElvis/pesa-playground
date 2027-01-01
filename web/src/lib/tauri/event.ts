import { invoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import {
	startRuntimeSync,
	type RuntimeEventEnvelope,
	type RuntimeSnapshot,
	type RuntimeTransport
} from '$lib/runtime/sync';

const tauriTransport: RuntimeTransport = {
	snapshot() {
		return invoke<RuntimeSnapshot>('runtime_snapshot');
	},
	async connect(cursor, handlers) {
		const buffered: RuntimeEventEnvelope[] = [];
		let replaying = true;
		let lastDelivered = cursor;

		const deliver = (event: RuntimeEventEnvelope) => {
			if (event.seq !== undefined) {
				if (event.seq <= lastDelivered) return;
				lastDelivered = event.seq;
			}
			handlers.onEvent(event);
		};

		const unlisten = await tauriListen<RuntimeEventEnvelope>('runtime_event', ({ payload }) => {
			if (replaying) {
				buffered.push(payload);
			} else {
				deliver(payload);
			}
		});

		try {
			const page = await invoke<{ cursor: number; events: RuntimeEventEnvelope[] }>(
				'runtime_events_since',
				{ cursor }
			);
			const merged = [...page.events, ...buffered].sort(
				(left, right) => (left.seq ?? 0) - (right.seq ?? 0)
			);
			for (const event of merged) {
				deliver(event);
			}
			replaying = false;
			handlers.onOpen();
		} catch (error) {
			replaying = false;
			await unlisten();
			throw error;
		}

		let closed = false;
		return {
			async close() {
				if (closed) return;
				closed = true;
				await unlisten();
				handlers.onClose();
			}
		};
	}
};

startRuntimeSync(tauriTransport);
