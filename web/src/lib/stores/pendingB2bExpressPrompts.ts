import { derived, writable } from 'svelte/store';
import type { PendingB2bExpressPrompt } from '$lib/api';

function sortPrompts(prompts: PendingB2bExpressPrompt[]): PendingB2bExpressPrompt[] {
	return [...prompts].sort(
		(left, right) =>
			new Date(left.requested_at).getTime() - new Date(right.requested_at).getTime()
	);
}

function createPendingB2bExpressPromptStore() {
	const store = writable<PendingB2bExpressPrompt[]>([]);

	function hydrate(prompts: PendingB2bExpressPrompt[]) {
		const unique = new Map<string, PendingB2bExpressPrompt>();
		for (const prompt of prompts) {
			unique.set(prompt.request_ref_id, prompt);
		}
		store.set(sortPrompts([...unique.values()]));
	}

	function upsert(prompt: PendingB2bExpressPrompt) {
		store.update((current) => {
			const next = current.filter((entry) => entry.request_ref_id !== prompt.request_ref_id);
			next.push(prompt);
			return sortPrompts(next);
		});
	}

	function remove(requestRefId: string) {
		store.update((current) => current.filter((entry) => entry.request_ref_id !== requestRefId));
	}

	const activePrompt = derived(store, (prompts) => prompts[0] ?? null);

	return {
		subscribe: store.subscribe,
		activePrompt,
		hydrate,
		upsert,
		remove
	};
}

export const pendingB2bExpressPrompts = createPendingB2bExpressPromptStore();
export const activePendingB2bExpressPrompt = pendingB2bExpressPrompts.activePrompt;
