<script lang="ts">
	import * as Sidebar from '$lib/components/ui/sidebar/index.js';
	import { ArrowRight, ArrowLeft, History } from 'lucide-svelte';
	import '../app.css';
	import { Button } from '$lib/components/ui/button/index.js';
	import { mode, ModeWatcher } from 'mode-watcher';
	import SunIcon from '@lucide/svelte/icons/sun';
	import MoonIcon from '@lucide/svelte/icons/moon';
	import { setMode } from 'mode-watcher';
	import { title } from '$lib/stores/title';
	import AppSidebar from '$lib/components/AppSidebar.svelte';
	import StkPushDialog from '$lib/components/StkPushDialog.svelte';
	import B2bExpressPromptDialog from '$lib/components/B2bExpressPromptDialog.svelte';
	import { Theme } from '$lib/api';
	import { onDestroy, onMount } from 'svelte';
	import { resolveStkPrompt, resolveB2bExpressPrompt } from '$lib/api';
	import { Toaster } from 'svelte-sonner';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import SmartSidebar from '$lib/components/SmartSidebar.svelte';
	import { sidebarStore } from '$lib/stores/sidebarStore';
	import ApiLogWidget from '$lib/components/widgets/ApiLogWidget.svelte';
	import McpStatusWidget from '$lib/components/widgets/McpStatusWidget.svelte';
	import { footerWidgetStore } from '$lib/stores/footerWidgetStore';
	import SplashScreen from '$lib/components/SplashScreen.svelte';
	import {
		WindowControls,
		closeSplashscreen,
		getSystemTheme,
		isDesktop,
		onSystemThemeChanged
	} from '$runtime/platform';
	import type { SystemTheme } from '$lib/platform/types';
	import { isApiReady, getUserByPhone, getProject, type UserResponse } from '$lib/api';
	import { DEFAULT_PROMPT_TIMEOUT_SECS } from '$lib/prompts';
	import { createKeymapManager, type KeymapManager } from '$lib/keymap';
	import {
		generateProjectSandboxKeymaps,
		globalKeymapActions,
		back,
		forward
	} from '$lib/actions/keymapActions';
	import { settings } from '$lib/stores/settings';
	import TransactionsNotification from '$lib/components/TransactionsNotification.svelte';
	import { initSandboxStatus } from '$lib/stores/sandboxStatus';
	import { waitForRuntimeReady } from '$lib/runtime/sync';
	import { activePendingStkPrompt, pendingStkPrompts } from '$lib/stores/pendingStkPrompts';
	import { activePendingB2bExpressPrompt, pendingB2bExpressPrompts } from '$lib/stores/pendingB2bExpressPrompts';
	import { get } from 'svelte/store';

	const keymapManager: KeymapManager = createKeymapManager();

	let themeSetting: Theme = $state(Theme.System);
	let systemTheme: SystemTheme = $state('light');
	let unlistenSystemTheme: (() => void) | undefined;

	settings.subscribe((current) => {
		themeSetting = current.theme ?? Theme.System;
	});

	$effect(() => {
		const effectiveTheme = themeSetting === Theme.System ? systemTheme : themeSetting;
		if (mode.current !== effectiveTheme) {
			setMode(effectiveTheme);
		}
	});

	let { children } = $props();

	let stkPushOpened: boolean = $state(false);
	let activeStkPrompt = $derived($activePendingStkPrompt);
	let b2bExpressOpened: boolean = $state(false);
	let activeB2bExpressPrompt = $derived($activePendingB2bExpressPrompt);
	let activeStkUser = $state<Awaited<ReturnType<typeof getUserByPhone>>>(null);
	let stkPromptTimeoutSecs: number = $state(DEFAULT_PROMPT_TIMEOUT_SECS);
	let b2bExpressPromptTimeoutSecs: number = $state(DEFAULT_PROMPT_TIMEOUT_SECS);
	let promptClockNow: number = $state(Date.now());
	let promptClock: ReturnType<typeof setInterval> | undefined;
	let titlebar: HTMLDivElement | null = $state(null);

	let showSplash = $state(true); // State for splash screen visibility

	onMount(async () => {
		promptClock = setInterval(() => {
			promptClockNow = Date.now();
		}, 200);
		void getSystemTheme()
			.then((theme) => {
				systemTheme = theme;
			})
			.catch((err) => console.error('Failed to read system theme:', err));
		void onSystemThemeChanged((theme) => {
			systemTheme = theme;
		})
			.then((unlisten) => {
				unlistenSystemTheme = unlisten;
			})
			.catch((err) => console.error('Failed to track system theme:', err));

		await waitForRuntimeReady();
		await settings.init();
		initSandboxStatus();
		const appSettings = get(settings);
		const projectSandboxKeymaps = await generateProjectSandboxKeymaps();
		const allAppKeymapActions = [...globalKeymapActions, ...projectSandboxKeymaps];
		keymapManager.initialize(allAppKeymapActions, appSettings);
		// Hide splash screen after a delay
		setTimeout(() => {
			showSplash = false;
			void closeSplashscreen();
		}, 1000); // Adjust delay as needed

		sidebarStore.register({
			id: 'api-logs',
			title: 'API Logs',
			icon: History,
			component: ApiLogWidget
		});

		// Pass URL params to store for initialization
		sidebarStore.initFromUrl(page.url.searchParams);

		// Set a timeout to resolve any pending widget that was not registered
		setTimeout(() => {
			sidebarStore.resolvePending();
		}, 500);
	});

	onDestroy(() => {
		unlistenSystemTheme?.();
		unlistenSystemTheme = undefined;
		if (promptClock) {
			clearInterval(promptClock);
			promptClock = undefined;
		}
	});

	function getPromptTimeoutFallback(kind: 'stk' | 'b2b_express'): number {
		const current = get(settings);
		return kind === 'stk'
			? (current.stk_prompt?.timeout_secs ?? DEFAULT_PROMPT_TIMEOUT_SECS)
			: (current.b2b_express_prompt?.timeout_secs ?? DEFAULT_PROMPT_TIMEOUT_SECS);
	}

	async function fetchPromptTimeout(
		projectId: number,
		kind: 'stk' | 'b2b_express',
		fallback: number
	): Promise<number> {
		try {
			const project = await getProject(projectId);
			const override =
				kind === 'stk'
					? project.stk_prompt?.timeout_secs
					: project.b2b_express_prompt?.timeout_secs;
			return override ?? fallback;
		} catch (error) {
			console.error(`Failed to load ${kind} prompt timeout:`, error);
			return fallback;
		}
	}

	$effect(() => {
		const prompt = activeStkPrompt;
		const fallback = getPromptTimeoutFallback('stk');
		if (!prompt) {
			stkPromptTimeoutSecs = fallback;
			return;
		}
		const checkoutId = prompt.checkout_id;
		stkPromptTimeoutSecs = fallback;
		let cancelled = false;
		void fetchPromptTimeout(prompt.project_id, 'stk', fallback).then((timeout) => {
			if (!cancelled && activeStkPrompt?.checkout_id === checkoutId) {
				stkPromptTimeoutSecs = timeout;
			}
		});
		return () => {
			cancelled = true;
		};
	});

	$effect(() => {
		const prompt = activeB2bExpressPrompt;
		const fallback = getPromptTimeoutFallback('b2b_express');
		if (!prompt) {
			b2bExpressPromptTimeoutSecs = fallback;
			return;
		}
		const requestRefId = prompt.request_ref_id;
		b2bExpressPromptTimeoutSecs = fallback;
		let cancelled = false;
		void fetchPromptTimeout(prompt.project_id, 'b2b_express', fallback).then((timeout) => {
			if (!cancelled && activeB2bExpressPrompt?.request_ref_id === requestRefId) {
				b2bExpressPromptTimeoutSecs = timeout;
			}
		});
		return () => {
			cancelled = true;
		};
	});

	$effect(() => {
		b2bExpressOpened = activeB2bExpressPrompt !== null;
	});

	$effect(() => {
		if (!activeStkPrompt) {
			stkPushOpened = false;
			activeStkUser = null;
			return;
		}
		stkPushOpened = true;
		activeStkUser = null;
		let cancelled = false;
		getUserByPhone(activeStkPrompt.user_phone)
			.then((user) => {
				if (!cancelled) {
					activeStkUser = user;
				}
			})
			.catch((err) => {
				console.error('Failed to load STK prompt user:', err);
			});
		return () => {
			cancelled = true;
		};
	});

	const { isCollapsed, activeWidget } = sidebarStore;

	// Effect to sync store state to URL
	$effect(() => {
		if (!page.url) return; // Ensure page store is hydrated

		const widgetId = $activeWidget?.id;
		const collapsed = $isCollapsed;
		const params = new URLSearchParams(page.url.searchParams);

		if (widgetId && !collapsed) {
			params.set('widget', widgetId);
		} else {
			params.delete('widget');
		}

		if (collapsed) {
			params.set('collapsed', 'true');
		} else {
			params.delete('collapsed');
		}

		const newSearch = params.toString().replace(/=$/, '');
		const currentSearch = page.url.search.replace(/^\?/, '');

		if (newSearch !== currentSearch) {
			const url = `${page.url.pathname}${newSearch ? `?${newSearch}` : ''}`;
			goto(url, {
				replaceState: true,
				noScroll: true,
				keepFocus: true
			});
		}
	});

	async function stkPushAction(e: CustomEvent) {
		let detail: { action: string; checkout_id: string } = e.detail;
		const prompt = get(pendingStkPrompts).find(
			(entry) => entry.checkout_id === detail.checkout_id
		);
		if (!prompt) {
			return;
		}

		let resolution: UserResponse;
		if (detail.action === 'correct_pin' || detail.action === 'wrong_pin') {
			const user =
				activeStkUser?.phone === prompt.user_phone
					? activeStkUser
					: await getUserByPhone(prompt.user_phone);
			if (!user) {
				return;
			}
			resolution = {
				accepted: { pin: detail.action === 'correct_pin' ? user.pin : `${user.pin}gg` }
			};
		} else if (detail.action === 'user_online') {
			resolution = 'offline';
		} else if (detail.action === 'timeout') {
			resolution = 'timeout';
		} else {
			resolution = 'cancelled';
		}

		await resolveStkPrompt(prompt.checkout_id, resolution);
	}

	async function b2bExpressPromptAction(e: CustomEvent) {
		let detail: {
			action: string;
			request_ref_id: string;
			operator_id: string;
			pin: string;
		} = e.detail;
		const prompt = get(pendingB2bExpressPrompts).find(
			(entry) => entry.request_ref_id === detail.request_ref_id
		);
		if (!prompt) {
			return;
		}

		let resolution: Parameters<typeof resolveB2bExpressPrompt>[1];
		if (detail.action === 'accept') {
			resolution = {
				accepted: {
					operator_id: detail.operator_id,
					pin: detail.pin
				}
			};
		} else if (detail.action === 'timeout') {
			resolution = 'timeout';
		} else if (detail.action === 'missing_nominated_number') {
			resolution = 'missing_nominated_number';
		} else if (detail.action === 'merchant_kyc_fail') {
			resolution = 'merchant_kyc_fail';
		} else if (detail.action === 'network_error') {
			resolution = 'network_error';
		} else if (detail.action === 'ussd_exception') {
			resolution = 'ussd_exception';
		} else {
			resolution = 'cancelled';
		}

		await resolveB2bExpressPrompt(prompt.request_ref_id, resolution);
	}

	function toggleMode() {
		if (mode.current === Theme.Light) {
			settings.set({ theme: Theme.Dark });
		} else {
			settings.set({ theme: Theme.Light });
		}
	}
</script>

<svelte:window on:keydown={keymapManager.handleKeyDown} />

{#if showSplash}
	<SplashScreen show={showSplash} />
{/if}

{#if $isApiReady}
	<ModeWatcher />
	<Sidebar.Provider>
		<div
			class="fixed top-0 left-0 z-1000 flex h-[36px] w-full items-center bg-green-800 pr-4 text-white shadow-lg transition-colors duration-500 select-none"
		>
			<Sidebar.Trigger class="cursor-pointer" />
			<div bind:this={titlebar} class="basis-full font-bold">{$title}</div>
			<Button onclick={toggleMode} variant="ghost" size="icon">
				<SunIcon
					class="h-[1.2rem] w-[1.2rem] scale-100 rotate-0 transition-all dark:scale-0 dark:-rotate-90"
				/>
				<MoonIcon
					class="absolute h-[1.2rem] w-[1.2rem] scale-0 rotate-90 transition-all dark:scale-100 dark:rotate-0"
				/>
				<span class="sr-only">Toggle theme</span>
			</Button>
			{#if isDesktop}
				<WindowControls {titlebar} />
			{/if}
		</div>
		<AppSidebar variant="sidebar" />

		<div class="mt-[36px] mb-[32px] h-[calc(100vh-72px)] w-full min-w-0">
			<div class="flex h-full w-full min-w-0 overflow-hidden">
				<div id="main-content" class="h-full min-w-0 flex-1 overflow-y-auto">
					{@render children()}
				</div>
				<aside
					id="right-sidebar"
					class="h-full shrink-0 overflow-hidden transition-[width] duration-200"
					class:w-[50px]={$isCollapsed}
					class:w-[350px]={!$isCollapsed}
					class:max-w-[55vw]={!$isCollapsed}
				>
					<SmartSidebar />
				</aside>
			</div>
		</div>

		<div
			class="fixed bottom-0 z-1000 flex h-[36px] w-full items-center justify-between border bg-muted px-2"
		>
			<div>
				<Button variant="ghost" onclick={back} class="cursor-pointer" aria-label="back">
					<ArrowLeft />
				</Button>
				<Button variant="ghost" onclick={forward} class="cursor-pointer" aria-label="foward">
					<ArrowRight />
				</Button>
			</div>

			<div class="flex flex-1 gap-4">
				{#each $footerWidgetStore as widget (widget.id)}
					<widget.component {...widget.props || {}} />
				{/each}
			</div>

			<div class="flex items-center gap-2">
				<McpStatusWidget />
				<TransactionsNotification />
			</div>
		</div>
	</Sidebar.Provider>
	<StkPushDialog
		bind:open={stkPushOpened}
		prompt={activeStkPrompt}
		user={activeStkUser}
		timeoutSecs={stkPromptTimeoutSecs}
		now={promptClockNow}
		on:action={stkPushAction}
	/>
	<B2bExpressPromptDialog
		bind:open={b2bExpressOpened}
		prompt={activeB2bExpressPrompt}
		timeoutSecs={b2bExpressPromptTimeoutSecs}
		now={promptClockNow}
		on:action={b2bExpressPromptAction}
	/>
	<Toaster position="top-right" richColors offset="40px" />
{/if}

<style>
	:global(body) {
		overflow: hidden;
	}
</style>
