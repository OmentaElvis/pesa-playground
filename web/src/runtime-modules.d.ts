declare module '$runtime/api-provider';
declare module '$runtime/event';

declare module '$runtime/platform' {
	import type { Component } from 'svelte';
	import type { McpStatus } from '$lib/platform/types';

	export const WindowControls: Component<{ titlebar: HTMLDivElement }>;
	export const isDesktop: boolean;
	export function closeSplashscreen(): Promise<void>;
	export function setWindowTitle(title: string): Promise<void>;
	export function getMcpStatus(): Promise<McpStatus | null>;
}
