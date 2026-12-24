import { writable } from 'svelte/store';
import { setWindowTitle } from '$runtime/platform';

const defaultTitle = 'Pesa Playground';
const titleStore = writable(defaultTitle);

export async function setTitle(newTitle: string) {
	titleStore.set(newTitle);

	try {
		await setWindowTitle(newTitle);
	} catch {
		if (typeof document !== 'undefined') {
			document.title = newTitle;
		}
	}
}

export async function resetTitle() {
	titleStore.set(defaultTitle);

	try {
		await setWindowTitle(defaultTitle);
	} catch {
		if (typeof document !== 'undefined') {
			document.title = defaultTitle;
		}
	}
}

export const title = {
	subscribe: titleStore.subscribe,
	set: setTitle,
	update: titleStore.update
};
