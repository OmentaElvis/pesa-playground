<script lang="ts">
	import { onMount } from 'svelte';
	import { invoke } from '$lib/api';
	import { settings } from '$lib/stores/settings';
	import * as Item from '$lib/components/ui/item/index.js';
	import { Switch } from '$lib/components/ui/switch';
	import { Button } from '$lib/components/ui/button';
	import { Copy, Plug } from 'lucide-svelte';
	import { toast } from 'svelte-sonner';

	type McpStatus = {
		enabled: boolean;
		url: string | null;
		profile: string;
		read_only: boolean;
	};

	let isDesktop = import.meta.env.MODE === 'tauri';
	let status = $state<McpStatus | null>(null);
	let saving = $state(false);

	async function refreshStatus() {
		if (!isDesktop) return;
		try {
			status = await invoke<McpStatus>('mcp_status');
		} catch (error) {
			console.error('Failed to read MCP status:', error);
		}
	}

	async function handleToggle(enabled: boolean) {
		saving = true;
		try {
			await settings.set({ mcp_enabled: enabled });
			await refreshStatus();
		} finally {
			saving = false;
		}
	}

	async function copyConfig(text: string, label: string) {
		try {
			await navigator.clipboard.writeText(text);
			toast.success(`${label} copied to clipboard.`);
		} catch (error) {
			toast.error(`Failed to copy ${label}: ${error}`);
		}
	}

	let httpConfig = $derived(
		status?.url
			? JSON.stringify(
					{
						mcpServers: {
							'pesa-playground': {
								url: status.url
							}
						}
					},
					null,
					2
				)
			: ''
	);

	onMount(refreshStatus);
</script>

{#if isDesktop}
	<div class="group/item rounded-md border border-border text-sm">
		<div class="flex flex-wrap items-center gap-4 p-4">
			<Item.Media>
				<Plug />
			</Item.Media>
			<Item.Content>
				<Item.Title>MCP server</Item.Title>
				<Item.Description>
					Expose Pesa Playground to AI clients over a loopback Streamable HTTP endpoint. Disabled by default.
				</Item.Description>
			</Item.Content>
			<Item.Actions>
				<Switch
					checked={$settings.mcp_enabled}
					disabled={saving}
					onCheckedChange={handleToggle}
				/>
			</Item.Actions>
		</div>

		{#if $settings.mcp_enabled}
			<div class="space-y-4 border-t border-border p-4">
				<div class="space-y-2">
					<p class="font-medium">HTTP endpoint</p>
					{#if status?.url}
						<div class="flex flex-wrap items-center gap-2">
							<code class="break-all rounded bg-muted px-2 py-1">{status.url}</code>
							<Button
								variant="outline"
								size="sm"
								onclick={() => copyConfig(status?.url ?? '', 'endpoint URL')}
							>
								<Copy class="h-3 w-3" />
								Copy URL
							</Button>
							<Button
								variant="outline"
								size="sm"
								onclick={() => copyConfig(httpConfig, 'HTTP client config')}
							>
								<Copy class="h-3 w-3" />
								Copy client config
							</Button>
						</div>
					{:else}
						<p class="text-muted-foreground">Starting endpoint...</p>
					{/if}
				</div>
				<p class="text-muted-foreground">
					The endpoint listens on 127.0.0.1 only and is reachable while the desktop app is
					running.
				</p>
			</div>
		{/if}
	</div>
{/if}
