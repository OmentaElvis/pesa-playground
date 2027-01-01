<script lang="ts">
	import { Button } from '$lib/components/ui/button';
	import { Badge } from '$lib/components/ui/badge';
	import * as Table from '$lib/components/ui/table';
	import { getBusiness, getBusinesses, type Business } from '$lib/api';
	import { formatAmount } from '$lib/utils';
	import { onMount } from 'svelte';

	type BusinessRow = Business & {
		workingBalance?: number;
		utilityBalance?: number;
	};

	let businesses: BusinessRow[] = $state([]);
	let loading = $state(true);

	async function loadBusinesses() {
		try {
			const list = await getBusinesses();
			businesses = await Promise.all(
				list.map(async (business) => {
					try {
						const summary = await getBusiness(business.id);
						return {
							...business,
							workingBalance: summary.mmf_account.balance,
							utilityBalance: summary.utility_account.balance
						};
					} catch {
						return business;
					}
				})
			);
		} finally {
			loading = false;
		}
	}

	onMount(() => {
		loadBusinesses();
	});
</script>

<div class="space-y-6 p-6 md:block">
	<div class="space-y-0.5">
		<div class="mb-6 flex w-full items-center justify-between">
			<div>
				<h2 class="text-3xl font-bold tracking-tight">Businesses</h2>
				<p class="text-muted-foreground">Manage your businesses, accounts, and projects.</p>
			</div>
		</div>

		<div class="overflow-hidden rounded-lg border bg-card shadow-sm">
			<Table.Root>
				<Table.Header class="bg-muted/70">
					<Table.Row class="border-b-2 border-border hover:bg-transparent">
						<Table.Head
							class="h-11 px-4 text-xs font-semibold tracking-wider text-muted-foreground uppercase"
						>
							Name
						</Table.Head>
						<Table.Head
							class="h-11 px-4 text-xs font-semibold tracking-wider text-muted-foreground uppercase"
						>
							Short code
						</Table.Head>
						<Table.Head
							class="h-11 px-4 text-right text-xs font-semibold tracking-wider text-muted-foreground uppercase"
						>
							Working account
						</Table.Head>
						<Table.Head
							class="h-11 px-4 text-right text-xs font-semibold tracking-wider text-muted-foreground uppercase"
						>
							Utility account
						</Table.Head>
						<Table.Head
							class="h-11 px-4 text-right text-xs font-semibold tracking-wider text-muted-foreground uppercase"
						>
							Charges
						</Table.Head>
						<Table.Head
							class="h-11 w-[100px] px-4 text-right text-xs font-semibold tracking-wider text-muted-foreground uppercase"
						>
							Actions
						</Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#if loading}
						<Table.Row>
							<Table.Cell colspan={6} class="h-20 text-center text-muted-foreground">
								Loading businesses...
							</Table.Cell>
						</Table.Row>
					{:else}
						{#each businesses as business (business.id)}
							<Table.Row class="hover:bg-muted/40">
								<Table.Cell class="px-4 py-3 font-medium">
									<span class="inline-flex items-center gap-2">
										{business.name}
										{#if business.short_code === '572572'}
											<Badge variant="outline">KRA</Badge>
										{/if}
									</span>
								</Table.Cell>
								<Table.Cell class="px-4 py-3 font-mono">{business.short_code}</Table.Cell>
								<Table.Cell class="px-4 py-3 text-right font-mono">
									{business.workingBalance === undefined
										? '-'
										: formatAmount(business.workingBalance / 100)}
								</Table.Cell>
								<Table.Cell class="px-4 py-3 text-right font-mono">
									{business.utilityBalance === undefined
										? '-'
										: formatAmount(business.utilityBalance / 100)}
								</Table.Cell>
								<Table.Cell class="px-4 py-3 text-right font-mono">
									{formatAmount(business.charges_amount / 100)}
								</Table.Cell>
								<Table.Cell class="px-4 py-3 text-right">
									<Button size="sm" variant="outline" href={`/businesses/${business.id}`}>
										View
									</Button>
								</Table.Cell>
							</Table.Row>
						{:else}
							<Table.Row>
								<Table.Cell colspan={6} class="h-20 text-center text-muted-foreground">
									No businesses found.
								</Table.Cell>
							</Table.Row>
						{/each}
					{/if}
				</Table.Body>
			</Table.Root>
		</div>
	</div>
</div>
