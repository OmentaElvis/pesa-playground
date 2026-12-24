import { invoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { McpStatus, SystemTheme } from '$lib/platform/types';
import WindowControls from './WindowControls.svelte';

export { WindowControls };

export const isDesktop = true;

export async function closeSplashscreen(): Promise<void> {
	await invoke('close_splashscreen');
}

export async function setWindowTitle(title: string): Promise<void> {
	await getCurrentWindow().setTitle(title);
}

export async function getMcpStatus(): Promise<McpStatus | null> {
	return invoke<McpStatus>('mcp_status');
}

export async function getSystemTheme(): Promise<SystemTheme> {
	try {
		const nativeTheme = await invoke<SystemTheme | null>('system_theme');
		if (nativeTheme === 'light' || nativeTheme === 'dark') {
			return nativeTheme;
		}
	} catch {
		// Fall back to the window theme and media query below.
	}

	const theme = await getCurrentWindow().theme();
	if (theme === 'light' || theme === 'dark') {
		return theme;
	}
	if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
		return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
	}
	return 'light';
}

export async function onSystemThemeChanged(
	handler: (theme: SystemTheme) => void
): Promise<() => void> {
	let lastKnown: SystemTheme | null = null;
	const update = (theme: SystemTheme) => {
		if (lastKnown === theme) return;
		lastKnown = theme;
		handler(theme);
	};

	void getSystemTheme()
		.then((theme) => {
			lastKnown = theme;
		})
		.catch(() => {});

	const unlistenNative = await tauriListen<SystemTheme>('system_theme_changed', ({ payload }) => {
		update(payload);
	});
	const unlistenWindow = await getCurrentWindow().onThemeChanged(({ payload }) => {
		update(payload);
	});

	let polling = false;
	const interval = setInterval(async () => {
		if (polling) return;
		polling = true;
		try {
			update(await getSystemTheme());
		} catch {
			// Keep the native listeners as the primary source.
		} finally {
			polling = false;
		}
	}, 5000);

	return () => {
		clearInterval(interval);
		unlistenNative();
		unlistenWindow();
	};
}
