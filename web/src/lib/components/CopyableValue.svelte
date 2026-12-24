<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Check, Copy } from 'lucide-svelte';
	import { toast } from 'svelte-sonner';
	import { cn } from '$lib/utils';

	let {
		value,
		label = 'Value',
		display,
		showIcon = false,
		class: className,
		children
	}: {
		value: string;
		label?: string;
		display?: string;
		showIcon?: boolean;
		class?: string;
		children?: Snippet;
	} = $props();

	let copied = $state(false);
	let resetTimer: ReturnType<typeof setTimeout> | undefined;

	async function handleCopy(event: MouseEvent) {
		event.preventDefault();
		event.stopPropagation();
		try {
			await navigator.clipboard.writeText(value);
			copied = true;
			toast.success(`${label} copied to clipboard.`);
			if (resetTimer) clearTimeout(resetTimer);
			resetTimer = setTimeout(() => {
				copied = false;
				resetTimer = undefined;
			}, 1500);
		} catch (error) {
			toast.error(`Failed to copy ${label.toLowerCase()}: ${error}`);
		}
	}

	$effect(() => {
		return () => {
			if (resetTimer) clearTimeout(resetTimer);
		};
	});
</script>

<button
	type="button"
	title={`Click to copy ${label.toLowerCase()}`}
	class={cn(
		'inline cursor-pointer text-inherit underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:underline focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none',
		className
	)}
	onclick={handleCopy}
>
	{#if children}
		{@render children()}
	{:else}
		{display ?? value}
	{/if}
	{#if showIcon}
		{#if copied}
			<Check class="ml-1 inline size-3 align-text-bottom" />
		{:else}
			<Copy class="ml-1 inline size-3 align-text-bottom opacity-70" />
		{/if}
	{/if}
</button>
