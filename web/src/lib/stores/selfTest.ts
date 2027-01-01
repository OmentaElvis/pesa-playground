import { writable } from 'svelte/store';
import {
	TestEvents,
	listen,
	runSelfTests,
	type EventName,
	type EventPayloadMap,
	type TestFinishPayload,
	type TestMode,
	type TestStartPayload,
	type TestStatus,
	type TestStepInfo
} from '$lib/api';

export interface SelfTestStep extends TestStepInfo {
	status: TestStatus;
	message: string;
	logs: string[];
}

export type SelfTestRunStatus = 'idle' | 'running' | 'passed' | 'failed';

export interface SelfTestState {
	mode: TestMode | null;
	status: SelfTestRunStatus;
	steps: SelfTestStep[];
	runnerLogs: string[];
	focusStepIndex: number | null;
	start: TestStartPayload | null;
	finish: TestFinishPayload | null;
}

const initialState: SelfTestState = {
	mode: null,
	status: 'idle',
	steps: [],
	runnerLogs: [],
	focusStepIndex: null,
	start: null,
	finish: null
};

function createSelfTestStore() {
	const store = writable<SelfTestState>(initialState);
	let generation = 0;
	let unlisteners: Array<() => Promise<void> | void> = [];
	let initPromise: Promise<void> | null = null;

	async function listenTyped<K extends EventName>(
		event: K,
		handler: (payload: EventPayloadMap[K]) => void
	) {
		return listen<EventPayloadMap[K]>(event, ({ payload }) => handler(payload));
	}

	async function init(): Promise<void> {
		if (initPromise) {
			return initPromise;
		}
		const currentGeneration = generation;
		initPromise = (async () => {
			const subscriptions = await Promise.all([
				listenTyped(TestEvents.Plan, (payload) => {
					store.update((state) => ({
						...state,
						status: 'running',
						steps: payload.steps.map((step) => ({
							...step,
							status: 'pending',
							message: '',
							logs: []
						}))
					}));
				}),
				listenTyped(TestEvents.Start, (payload) => {
					store.update((state) => ({
						...state,
						mode: payload.mode,
						start: payload,
						status: 'running'
					}));
				}),
				listenTyped(TestEvents.StepUpdate, (payload) => {
					store.update((state) => {
						const steps = state.steps.map((step, index) =>
							index === payload.index && step.name === payload.name
								? { ...step, status: payload.status, message: payload.message ?? '' }
								: step
						);
						const shouldFocus =
							payload.status === 'running' ||
							payload.status === 'failed' ||
							payload.status === 'panicked' ||
							payload.status === 'timed_out';
						return {
							...state,
							steps,
							focusStepIndex: shouldFocus ? payload.index : state.focusStepIndex
						};
					});
				}),
				listenTyped(TestEvents.ProgressLog, (payload) => {
					if (payload.runner) {
						store.update((state) => ({
							...state,
							runnerLogs: [...state.runnerLogs, payload.message]
						}));
						return;
					}
					store.update((state) => ({
						...state,
						steps: state.steps.map((step, index) =>
							index === payload.index
								? { ...step, logs: [...step.logs, `${payload.message}\n`] }
								: step
						)
					}));
				}),
				listenTyped(TestEvents.Finish, (payload) => {
					const status: SelfTestRunStatus =
						payload.status === 'passed'
							? 'passed'
							: payload.status === 'failed' ||
								  payload.status === 'panicked' ||
								  payload.status === 'timed_out'
								? 'failed'
								: 'running';
					store.update((state) => ({
						...state,
						status,
						finish: payload
					}));
				})
			]);

			if (currentGeneration !== generation) {
				await Promise.all(subscriptions.map((unlisten) => unlisten()));
				return;
			}
			unlisteners = subscriptions;
		})();
		return initPromise;
	}

	function destroy() {
		generation += 1;
		initPromise = null;
		const subscriptions = unlisteners;
		unlisteners = [];
		for (const unlisten of subscriptions) {
			void Promise.resolve(unlisten()).catch(() => {});
		}
	}

	async function start(mode: TestMode): Promise<void> {
		store.set({
			...initialState,
			mode,
			status: 'running'
		});
		try {
			await runSelfTests(mode);
		} catch (error) {
			store.update((state) => ({
				...state,
				status: 'idle'
			}));
			throw error;
		}
	}

	return {
		subscribe: store.subscribe,
		init,
		destroy,
		start
	};
}

export const selfTest = createSelfTestStore();
