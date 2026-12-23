import { writable } from 'svelte/store';
import { listApiLogs, listen, type ApiLog, type UnlistenFn } from '$lib/api';

function createApiLogStore() {
	const logs = writable<ApiLog[]>([]);
	let hydrated = false;
	let isInitialized = false;
	let unlisten: UnlistenFn | null = null;

	function hydrate(initialLogs: ApiLog[]) {
		hydrated = true;
		logs.set(
			[...initialLogs].sort(
				(a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime()
			)
		);
	}

	async function init() {
		if (isInitialized) {
			return;
		}
		isInitialized = true;

		try {
			if (!hydrated) {
				const initialLogs = await listApiLogs({ limit: 50 });
				hydrate(initialLogs);
			}

			unlisten = await listen<ApiLog>('new_api_log', (event) => {
				logs.update((currentLogs) => {
					if (currentLogs.some((log) => log.id === event.payload.id)) {
						return currentLogs;
					}
					return [event.payload, ...currentLogs];
				});
			});
		} catch (error) {
			console.error('Failed to initialize API log store:', error);
			isInitialized = false; // Allow retrying if initialization failed
		}
	}

	function destroy() {
		if (unlisten) {
			unlisten();
			unlisten = null;
		}
		isInitialized = false;
		hydrated = false;
		logs.set([]);
	}

	return {
		subscribe: logs.subscribe,
		hydrate,
		init,
		destroy
	};
}

export const apiLogStore = createApiLogStore();
