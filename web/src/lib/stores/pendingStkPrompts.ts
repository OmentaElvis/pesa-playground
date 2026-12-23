import { derived, writable } from 'svelte/store';
import type { PendingStkPrompt, StkpushEvent } from '$lib/api';

function sortPrompts(prompts: PendingStkPrompt[]): PendingStkPrompt[] {
	return [...prompts].sort(
		(left, right) =>
			new Date(left.requested_at).getTime() - new Date(right.requested_at).getTime()
	);
}

function createPendingStkPromptStore() {
	const store = writable<PendingStkPrompt[]>([]);

	function hydrate(prompts: PendingStkPrompt[]) {
		const unique = new Map<string, PendingStkPrompt>();
		for (const prompt of prompts) {
			unique.set(prompt.checkout_id, prompt);
		}
		store.set(sortPrompts([...unique.values()]));
	}

	function upsert(payload: StkpushEvent, emittedAt?: string) {
		const prompt: PendingStkPrompt = {
			checkout_id: payload.checkout_id,
			project_id: payload.project.id,
			user_phone: payload.user.phone,
			business_name: payload.business_name,
			amount: payload.amount,
			requested_at: emittedAt ?? new Date().toISOString()
		};
		store.update((current) => {
			const next = current.filter((entry) => entry.checkout_id !== prompt.checkout_id);
			next.push(prompt);
			return sortPrompts(next);
		});
	}

	function remove(checkoutId: string) {
		store.update((current) => current.filter((entry) => entry.checkout_id !== checkoutId));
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

export const pendingStkPrompts = createPendingStkPromptStore();
export const activePendingStkPrompt = pendingStkPrompts.activePrompt;
