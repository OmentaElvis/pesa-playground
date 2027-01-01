<script lang="ts">
	import * as Sidebar from '$lib/components/ui/sidebar/index.js';
	import { type ComponentProps } from 'svelte';
	import { Users, Settings, LayoutDashboard, Info, KeyIcon, Building2 } from 'lucide-svelte';
	import { sandboxes, type SandboxStatus } from '$lib/stores/sandboxStatus';
	import { getAllKeymapActionsStore } from '$lib/keymap';
	import Separator from './ui/separator/separator.svelte';
	import { scale } from 'svelte/transition';
	import { elasticOut } from 'svelte/easing';

	let sidebar = Sidebar.useSidebar();
	sidebar.setOpen(false);
	const allKeymapActions = getAllKeymapActionsStore();

	function getSandboxStatusLabel(status: SandboxStatus): string {
		switch (status) {
			case 'on':
				return 'Running';
			case 'starting':
				return 'Starting';
			case 'error':
				return 'Error';
			default:
				return 'Stopped';
		}
	}

	function getSandboxStatusClass(status: SandboxStatus): string {
		switch (status) {
			case 'on':
				return 'bg-green-700';
			case 'starting':
				return 'bg-orange-500';
			case 'error':
				return 'bg-red-500';
			default:
				return 'bg-muted-foreground';
		}
	}

	let {
		ref = $bindable(null),
		collapsible = 'icon',
		...restProps
	}: ComponentProps<typeof Sidebar.Root> = $props();
</script>

<Sidebar.Root class="mt-[36px]" {collapsible} {...restProps}>
	<Sidebar.Content>
		<Sidebar.Group>
			<Sidebar.GroupLabel>
				<span>Overview</span>
			</Sidebar.GroupLabel>
			<Sidebar.GroupContent>
				<Sidebar.Menu>
					<Sidebar.MenuItem>
						<Sidebar.MenuButton>
							{#snippet child({ props })}
								<a {...props} href="/projects">
									<LayoutDashboard class="size-4" />
									<span>Projects</span>
								</a>
							{/snippet}
						</Sidebar.MenuButton>
					</Sidebar.MenuItem>
					<Sidebar.MenuItem>
						<Sidebar.MenuButton>
							{#snippet child({ props })}
								<a {...props} href="/businesses">
									<Building2 class="size-4" />
									<span>Businesses</span>
								</a>
							{/snippet}
						</Sidebar.MenuButton>
					</Sidebar.MenuItem>
					<Sidebar.MenuItem>
						<Sidebar.MenuButton>
							{#snippet child({ props })}
								<a {...props} href="/users">
									<Users size={20} />
									<span>Users</span>
								</a>
							{/snippet}
						</Sidebar.MenuButton>
					</Sidebar.MenuItem>
					<Sidebar.MenuItem>
						<Sidebar.MenuButton>
							{#snippet child({ props })}
								<a {...props} href="/settings/credentials">
									<KeyIcon size={20} />
									<span>Keys</span>
								</a>
							{/snippet}
						</Sidebar.MenuButton>
					</Sidebar.MenuItem>
					<Sidebar.MenuItem>
						<Sidebar.MenuButton>
							{#snippet child({ props })}
								<a {...props} href="/settings">
									<Settings size={20} />
									<span>Settings</span>
								</a>
							{/snippet}
						</Sidebar.MenuButton>
					</Sidebar.MenuItem>
					<Separator class="mt-8" />
					{#each $sandboxes as [_, info] (info.project_id)}
						{@const toggleShortcut = $allKeymapActions.get(
							`project.sandbox.toggle.${info.project_id}`
						)?.shortcut}
						<div in:scale={{ start: 0, duration: 600, easing: elasticOut }}>
							<Sidebar.MenuItem>
								<Sidebar.MenuButton
									showTooltipWhenExpanded
									tooltipContentProps={{ class: 'max-w-xs' }}
								>
									{#snippet tooltipContent()}
										<div class="space-y-1.5 text-xs">
											<div class="flex items-center gap-2 text-sm font-semibold">
												<span
													class="size-2 shrink-0 rounded-full {getSandboxStatusClass(info.status)}"
												></span>
												{info.name}
											</div>
											<p class="text-primary-foreground/80">
												Local mock M-PESA sandbox for this project.
											</p>
											<div class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
												<span class="text-primary-foreground/70">Status</span>
												<span>{getSandboxStatusLabel(info.status)}</span>
												<span class="text-primary-foreground/70">Address</span>
												<span class="font-mono">{info.host}:{info.port}</span>
												<span class="text-primary-foreground/70">Project</span>
												<span>#{info.project_id}</span>
												{#if toggleShortcut}
													<span class="text-primary-foreground/70">Toggle</span>
													<span>
														<kbd
															class="rounded border border-primary-foreground/30 bg-primary-foreground/10 px-1 py-0.5 font-mono text-[10px] uppercase"
														>
															{toggleShortcut}
														</kbd>
													</span>
												{/if}
											</div>
											{#if info.error}
												<p class="text-red-200">{info.error}</p>
											{/if}
										</div>
									{/snippet}
									{#snippet child({ props })}
										<a {...props} href="/projects/{info.project_id}">
											<div
												class="size-[16px] min-w-[16px] rounded-full {getSandboxStatusClass(
													info.status
												)}"
											></div>
											<span>
												{info.name}
												<b>{info.port}</b>
											</span>
										</a>
									{/snippet}
								</Sidebar.MenuButton>
							</Sidebar.MenuItem>
						</div>
					{/each}
				</Sidebar.Menu>
			</Sidebar.GroupContent>
		</Sidebar.Group>
	</Sidebar.Content>
	<Sidebar.Footer class="mb-[36px]">
		<Sidebar.MenuItem>
			<Sidebar.MenuButton>
				{#snippet child({ props })}
					<a {...props} href="/info">
						<Info size={20} />
						<span>Info</span>
					</a>
				{/snippet}
			</Sidebar.MenuButton>
		</Sidebar.MenuItem>
		<br />
	</Sidebar.Footer>
	<Sidebar.Rail />
</Sidebar.Root>
