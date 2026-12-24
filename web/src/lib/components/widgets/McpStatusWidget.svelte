<script lang="ts">
	import { Plug } from 'lucide-svelte';
	import { toast } from 'svelte-sonner';
	import * as Tooltip from '$lib/components/ui/tooltip/index.js';
	import { getMcpStatus } from '$runtime/platform';
	import type { McpStatus } from '$lib/platform/types';
	import { settings } from '$lib/stores/settings';

	let status = $state<McpStatus | null>(null);
	let endpointUrl = $derived(status?.url ?? null);
	let requestVersion = 0;

	async function refreshStatus(enabled: boolean) {
		const version = ++requestVersion;
		try {
			const next = await getMcpStatus();
			if (version !== requestVersion || !enabled) return;
			status = next;
		} catch (error) {
			if (version === requestVersion) {
				console.error('Failed to read MCP status:', error);
			}
		}
	}

	$effect(() => {
		const enabled = $settings.mcp_enabled;
		if (!enabled) {
			requestVersion += 1;
			status = null;
			return;
		}
		void refreshStatus(enabled);
	});

	async function copyUrl(url: string) {
		try {
			await navigator.clipboard.writeText(url);
			toast.success('MCP endpoint URL copied to clipboard.');
		} catch (error) {
			toast.error(`Failed to copy MCP endpoint URL: ${error}`);
		}
	}
</script>

{#if $settings.mcp_enabled && status?.enabled}
	<Tooltip.Root>
		<Tooltip.Trigger>
			{#snippet child({ props })}
				<div {...props} class="flex min-w-0 items-center gap-2 px-2 text-xs">
					<Plug class="h-4 w-4 shrink-0 text-green-600" />
					<span class="font-semibold">MCP</span>
					{#if endpointUrl}
						<button
							type="button"
							class="max-w-[240px] cursor-pointer truncate font-mono text-muted-foreground hover:text-foreground hover:underline"
							onclick={() => copyUrl(endpointUrl ?? '')}
						>
							{endpointUrl}
						</button>
					{:else}
						<span class="text-muted-foreground">Starting...</span>
					{/if}
				</div>
			{/snippet}
		</Tooltip.Trigger>
		<Tooltip.Content side="top" sideOffset={8} class="max-w-xs">
			Model Context Protocol server. AI clients can connect to this loopback URL to inspect and
			control Pesa Playground while the app is running. Click the URL to copy it.
		</Tooltip.Content>
	</Tooltip.Root>
{/if}
