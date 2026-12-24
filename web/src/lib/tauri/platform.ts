import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { McpStatus } from '$lib/platform/types';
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
