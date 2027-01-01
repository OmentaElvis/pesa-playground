import type { McpStatus, SystemTheme } from '$lib/platform/types';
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
	try {
		const response = await fetch('/health');
		if (!response.ok) return null;
		const data = await response.json();
		if (typeof data?.mcp_enabled !== 'boolean') return null;
		return {
			enabled: data.mcp_enabled,
			url: typeof data.mcp_url === 'string' ? data.mcp_url : null,
			profile: typeof data.mcp_profile === 'string' ? data.mcp_profile : 'core',
			read_only: data.mcp_read_only === true
		};
	} catch {
		return null;
	}
}

export async function getSystemTheme(): Promise<SystemTheme> {
	if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
		return 'light';
	}
	return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

export async function onSystemThemeChanged(
	handler: (theme: SystemTheme) => void
): Promise<() => void> {
	if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
		return () => {};
	}
	const query = window.matchMedia('(prefers-color-scheme: dark)');
	const listener = (event: MediaQueryListEvent) => {
		handler(event.matches ? 'dark' : 'light');
	};
	query.addEventListener('change', listener);
	return () => query.removeEventListener('change', listener);
}
