import type { McpStatus } from '$lib/platform/types';
import WindowControls from './WindowControls.svelte';

export { WindowControls };

export const isDesktop = false;

export async function closeSplashscreen(): Promise<void> {
	// Browser builds do not have a native splashscreen window.
}

export async function setWindowTitle(title: string): Promise<void> {
	if (typeof document !== 'undefined') {
		document.title = title;
	}
}

export async function getMcpStatus(): Promise<McpStatus | null> {
	return null;
}
