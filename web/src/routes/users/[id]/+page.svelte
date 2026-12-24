<script lang="ts">
	import {
		Phone,
		Wallet,
		EllipsisVertical,
		CardSim,
		Banknote,
		Save,
		LoaderCircle,
		MessageSquareMore,
		SheetIcon
	} from 'lucide-svelte';
	import { formatAmount, getInitials } from '$lib/utils';
	import CopyableValue from '$lib/components/CopyableValue.svelte';
	import TransactionMessages from '$lib/components/users/TransactionList.svelte';
	import TransactionList from '$lib/components/TransactionList.svelte';
	import { page } from '$app/state';
	import {
		getUser,
		getTransactionHistory,
		TransactionType,
		transfer,
		type TransactionHistoryEntry,
		type User as UserDetails,
		type HistoryFilter,
		type FullTransactionLog
	} from '$lib/api';
	import * as DropdownMenu from '$lib/components/ui/dropdown-menu/index.js';
	import { Button } from '$lib/components/ui/button';
	import SimToolkit from '$lib/components/users/SimToolkit.svelte';
	import DiceBearAvatar from '$lib/components/ui/avatar/DiceBearAvatar.svelte';
	import * as Dialog from '$lib/components/ui/dialog';
	import { Label } from '$lib/components/ui/label';
	import { Input } from '$lib/components/ui/input';
	import { toast } from 'svelte-sonner';
	import { onMount } from 'svelte';
	import { listen } from '$lib/api';
	import { activeUserPageId } from '$lib/stores/activePageStore';
	import { sidebarStore } from '$lib/stores/sidebarStore';
	import { transactionLogStore } from '$lib/stores/transactionLogStore';
	import * as ToggleGroup from '$lib/components/ui/toggle-group/index.js';
	import { urlStateManager } from '$lib/utils/urlState';
	import { writable } from 'svelte/store';

	let id = $derived(page.params.id);
	let user = $state<UserDetails | null>(null);
	let transactions = $state<TransactionHistoryEntry[]>([]);
	let loading = $state(true);
	let loadError = $state<unknown>(null);
	let requestVersion = 0;

	function fetchTransactions(targetId = Number(id)) {
		const filter: HistoryFilter = {
			scope: { type: 'User', id: targetId },
			pagination: { limit: 200, offset: 0 },
			sorting: { by: 'date', direction: 'Asc' }
		};
		return getTransactionHistory(filter);
	}

	async function loadPage(targetId: number) {
		const version = ++requestVersion;
		loading = true;
		loadError = null;
		user = null;
		transactions = [];
		try {
			const [loadedUser, loadedTransactions] = await Promise.all([
				getUser(targetId),
				fetchTransactions(targetId)
			]);
			if (version !== requestVersion) return;
			user = loadedUser;
			transactions = loadedTransactions;
		} catch (error) {
			if (version !== requestVersion) return;
			loadError = error;
		} finally {
			if (version === requestVersion) {
				loading = false;
			}
		}
	}

	async function refreshUserData() {
		const targetId = Number(id);
		const version = requestVersion;
		try {
			const [loadedUser, loadedTransactions] = await Promise.all([
				getUser(targetId),
				fetchTransactions(targetId)
			]);
			if (version !== requestVersion) return;
			user = loadedUser;
			transactions = loadedTransactions;
		} catch (error) {
			console.error(`Refreshing user ${id} failed:`, error);
		}
	}

	$effect(() => {
		void loadPage(Number(id));
	});

	let fundsToAdd = $state(1000);
	let depositDialogOpen = $state(false);
	let addingDeposit = $state(false);
	let viewMode = writable('messages');

	async function handleDepositFunds() {
		let user_details = user;
		if (!user_details) return;

		try {
			addingDeposit = true;
			await transfer(null, user_details.account_id, fundsToAdd * 100, TransactionType.Deposit);

			toast.success(
				`Deposited ${formatAmount(fundsToAdd)} to ${user_details.name} ${user_details.phone}`
			);
		} catch (err) {
			console.log(err);
			toast.error('' + err);
		} finally {
			addingDeposit = false;
			depositDialogOpen = false;
		}
	}

	$effect(() => {
		const currentUser = user;
		if (!currentUser) return;

		sidebarStore.register({
			id: 'user-stk-menu',
			title: `${currentUser.name}'s Sim Toolkit`,
			icon: CardSim,
			component: SimToolkit,
			props: {
				user: currentUser,
				onShowTransactionsTable: () => viewMode.set('table')
			}
		});
	});

	onMount(() => {
		// Set active user page ID
		activeUserPageId.set(Number(id));
		transactionLogStore.removeByUser(Number(id));

		// get default view mode
		const { destroy } = urlStateManager.sync({
			transactionsView: viewMode
		});

		// Listen for new transactions to refresh data without remounting the page.
		const unlisten = listen<FullTransactionLog>('new_transaction', (event) => {
			const targetId = Number(id);
			const isRelated = event.payload.to_id === targetId || event.payload.from_id === targetId;
			if (isRelated) {
				console.log(`Refreshing user ${id} due to new transaction.`);
				void refreshUserData();
			}
		});

		// Cleanup on component destroy
		return () => {
			requestVersion += 1;
			activeUserPageId.set(null);
			unlisten.then((f) => f());
			sidebarStore.unregister('user-stk-menu');
			destroy();
		};
	});
</script>

<div class="flex h-full min-w-0 flex-col">
	<!-- Header -->
	{#if loading && !user}
		Loading user
	{:else if loadError}
		<div class="p-4">
			Failed to get user({id}): {loadError}
		</div>
	{:else if !user}
		User not found
	{:else}
		<div class="shrink-0 border-b border-gray-200 p-4 dark:border-gray-800">
				<div class="flex items-center justify-between">
					<div class="flex flex-1 items-center gap-3">
						<div class="h-12 w-12">
							<DiceBearAvatar
								seed={`${user.account_id}-${user.name}`}
								fallback={getInitials(user.name)}
							/>
						</div>
						<div>
							<h1 class="text-xl font-semibold">{user.name}</h1>
							<div class="flex items-center gap-4 text-sm">
								<span class="flex items-center gap-1">
									<Phone size={14} />
									<CopyableValue
										value={`+${user.phone}`}
										label="Phone number"
										showIcon
										class="font-medium"
									/>
								</span>
								<span class="flex items-center gap-1">
									<Wallet size={14} />
									Balance:
									<b class="text-green-600 dark:text-green-500">
										{formatAmount(user.balance / 100)}
									</b>
								</span>
							</div>
						</div>
					</div>
					<ToggleGroup.Root size="sm" bind:value={$viewMode} type="single" class="mr-4">
						<ToggleGroup.Item value="messages" aria-label="Toggle bold">
							<MessageSquareMore class="size-4" />
						</ToggleGroup.Item>
						<ToggleGroup.Item value="table" aria-label="Toggle italic">
							<SheetIcon class="size-4" />
						</ToggleGroup.Item>
					</ToggleGroup.Root>
					<DropdownMenu.Root>
						<DropdownMenu.Trigger>
							<EllipsisVertical />
						</DropdownMenu.Trigger>
						<DropdownMenu.Content>
							<DropdownMenu.Group>
								<DropdownMenu.Label>{user.name}</DropdownMenu.Label>
								<DropdownMenu.Separator />
							</DropdownMenu.Group>
							<DropdownMenu.Group>
								<Dialog.Root bind:open={depositDialogOpen}>
									<Dialog.Trigger>
										<Button variant="ghost"><Banknote /> Deposit funds</Button>
									</Dialog.Trigger>
									<Dialog.Content>
										<Dialog.Header>
											<Dialog.Title>Add funds to {user.name}</Dialog.Title>
											<Dialog.Description>
												Current balance <span class="font-bold text-green-600">
													{formatAmount(user.balance)}
												</span>
											</Dialog.Description>
										</Dialog.Header>
										<div class="mt-2 grid gap-2">
											<Label for="shortCode">Amount</Label>
											<Input
												id="amount"
												type="number"
												min={1}
												max={99999999}
												bind:value={fundsToAdd}
											/>
										</div>
										<div>
											<Button
												variant="outline"
												onclick={() => (fundsToAdd = fundsToAdd + 1)}
												class="mt-4"
											>
												+ 1
											</Button>
											<Button
												variant="outline"
												onclick={() => (fundsToAdd = fundsToAdd + 10)}
												class="mt-4"
											>
												+ 10
											</Button>
											<Button
												variant="outline"
												onclick={() => (fundsToAdd = fundsToAdd + 50)}
												class="mt-4"
											>
												+ 50
											</Button>
											<Button
												variant="outline"
												onclick={() => (fundsToAdd = fundsToAdd + 100)}
												class="mt-4"
											>
												+ 100
											</Button>
											<Button
												variant="outline"
												onclick={() => (fundsToAdd = fundsToAdd + 250)}
												class="mt-4"
											>
												+ 250
											</Button>
											<Button
												variant="outline"
												onclick={() => (fundsToAdd = fundsToAdd + 500)}
												class="mt-4"
											>
												+ 500
											</Button>
											<Button
												variant="outline"
												onclick={() => (fundsToAdd = fundsToAdd + 1000)}
												class="mt-4"
											>
												+ 1000
											</Button>
										</div>
										<div>
											<Button onclick={handleDepositFunds} disabled={addingDeposit} class="mt-4">
												{#if addingDeposit}
													<LoaderCircle class="animate-spin" />
												{:else}
													<Save />
												{/if}
												Deposit funds
											</Button>
										</div>
									</Dialog.Content>
								</Dialog.Root>
							</DropdownMenu.Group>
						</DropdownMenu.Content>
					</DropdownMenu.Root>
				</div>
			</div>

			<!-- Transactions -->
			{#if $viewMode == 'messages'}
				<TransactionMessages {transactions} {user} />
			{:else}
				<div class="min-h-0 flex-1 p-4">
					<TransactionList
						scope={{
							type: 'User',
							id: user.account_id
						}}
						{transactions}
						fillHeight
					/>
				</div>
			{/if}
	{/if}
</div>
