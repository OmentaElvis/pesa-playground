<script lang="ts">
	import type {
		CalculatedDirection as CalculatedTransactionDirection,
		TransactionHistoryEntry,
		User as UserDetails
	} from '$lib/api';
	import { MessageSquare, ArrowUpRight, ArrowDownLeft } from 'lucide-svelte';
	import {
		formatTransactionAmount,
		formatTransactionDate,
		getTransactionDirection,
		resolveAccountAndNavigate,
		TransactionStatus,
		TransactionType
	} from '$lib/api';
	import { ScrollArea } from '$lib/components/ui/scroll-area/index.js';
	import CopyableValue from '$lib/components/CopyableValue.svelte';
	import { goto } from '$app/navigation';
	import { tick } from 'svelte';

	let {
		transactions,
		user
	}: {
		transactions: TransactionHistoryEntry[];
		user: UserDetails | null;
	} = $props();

	let container: HTMLDivElement | undefined = $state();
	let initialized = false;
	let knownTransactionIds = new Set<string>();
	let animatedTransactionIds = $state<Set<string>>(new Set());

	async function scrollToBottom(smooth = false) {
		await tick();
		const viewport = container?.querySelector('[data-slot="scroll-area-viewport"]');
		if (!(viewport instanceof HTMLElement)) return;
		const reduceMotion =
			typeof window !== 'undefined' &&
			window.matchMedia('(prefers-reduced-motion: reduce)').matches;
		viewport.scrollTo({
			top: viewport.scrollHeight,
			behavior: smooth && !reduceMotion ? 'smooth' : 'auto'
		});
	}

	$effect(() => {
		const currentIds = new Set(transactions.map((transaction) => transaction.transaction_id));
		const addedIds = [...currentIds].filter((id) => !knownTransactionIds.has(id));
		const hasNewMessages = initialized && addedIds.length > 0;
		if (hasNewMessages) {
			animatedTransactionIds = new Set(addedIds);
		}
		initialized = true;
		knownTransactionIds = currentIds;
		void scrollToBottom(hasNewMessages);
	});

	function getTransactionIcon(
		transaction: TransactionHistoryEntry,
		direction: CalculatedTransactionDirection
	) {
		if (transaction.status === TransactionStatus.Completed) {
			if (direction === 'Outflow') {
				return ArrowUpRight;
			} else if (direction === 'Inflow') {
				return ArrowDownLeft;
			}
		}
		return MessageSquare;
	}

	function getTransactionColor(direction: CalculatedTransactionDirection) {
		switch (direction) {
			case 'Inflow':
				return 'text-green-500';
			case 'Outflow':
				return 'text-red-500';
			default:
				return 'text-blue-500';
		}
	}

	function formatValues(
		transaction: TransactionHistoryEntry,
		direction: CalculatedTransactionDirection
	) {
		const amount = formatTransactionAmount(transaction.amount);
		let newBalance;
		if (direction === 'Inflow') {
			newBalance = formatTransactionAmount(transaction.receiver_balance || 0);
		} else {
			newBalance = formatTransactionAmount(transaction.sender_balance || 0);
		}
		const date = formatTransactionDate(transaction.date);
		const time = new Date(transaction.date).toLocaleTimeString('en-US', {
			hour: '2-digit',
			minute: '2-digit',
			hour12: false
		});
		const transactionId = transaction.transaction_id;
		const cost = formatTransactionAmount(transaction.fee);

		return { amount, newBalance, date, time, transactionId, cost };
	}

	function isSentTransaction(direction: CalculatedTransactionDirection): boolean {
		return direction === 'Outflow';
	}
</script>

<div bind:this={container} class="mx-4 h-full overflow-auto">
	<ScrollArea class="mx-auto h-full">
		{#if transactions.length > 0}
			{#each transactions as transaction (transaction.transaction_id)}
				{@const direction = getTransactionDirection(transaction, user?.account_id)}
				{@const { date, time, amount, cost, newBalance, transactionId } = formatValues(
					transaction,
					direction
				)}
				{@const Icon = getTransactionIcon(transaction, direction)}
				<div
					class="m-4 flex {isSentTransaction(direction) ? 'justify-end' : 'justify-start'}"
					class:message-in={animatedTransactionIds.has(transaction.transaction_id)}
				>
					<div
						class="w-fit max-w-[85%] max-w-md min-w-48 rounded-lg p-3 shadow-md {isSentTransaction(
							direction
						)
							? 'rounded-br-none bg-green-800 text-white'
							: 'rounded-bl-none bg-background'}"
					>
						<div class="mb-1 flex items-center gap-2">
							<Icon size={16} class={getTransactionColor(direction)} />
							<span
								class="text-xs {!isSentTransaction(direction)
									? 'text-foreground'
									: 'text-gray-300'}"
							>
								{date} at {time}
							</span>
						</div>
						<p class="text-sm leading-relaxed">
							{#if transaction.transaction_type === TransactionType.SendMoney && direction === 'Outflow'}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								sent to
								<button
									class="cursor-pointer hover:underline"
									onclick={() => resolveAccountAndNavigate(transaction.receiver_id, goto)}
								>
									<b>{transaction.receiver_name}</b>
								</button>
								on {date} at {time}. New M-PESA balance is {newBalance}. Transaction cost, {cost}
							{:else if transaction.transaction_type === TransactionType.SendMoney && direction === 'Inflow'}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								received from
								<button
									class="cursor-pointer hover:underline"
									onclick={() => resolveAccountAndNavigate(transaction.sender_id || 0, goto)}
								>
									<b>{transaction.sender_name}</b>
								</button>
								on {date} at {time}. New M-PESA balance is {newBalance}.
							{:else if transaction.transaction_type === TransactionType.Deposit}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed. Deposit
								<b>{amount}</b>
								on {date} at {time}. New M-PESA balance is {newBalance}.
							{:else if transaction.transaction_type === TransactionType.Paybill}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								paid to Pay Bill
								<button
									class="cursor-pointer hover:underline"
									onclick={() => resolveAccountAndNavigate(transaction.receiver_id, goto)}
								>
									<b>{transaction.receiver_name}</b>
								</button>
								{#if transaction.notes?.type === 'PaybillPayment'}
									for account
									<CopyableValue
										value={transaction.notes.data.bill_ref_number}
										label="Bill reference"
									/>
								{/if}
								on {date} at {time}. New M-PESA balance is {newBalance}. Transaction cost, {cost}
							{:else if transaction.transaction_type === TransactionType.BuyGoods}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								paid to Buy Goods
								<button
									class="cursor-pointer hover:underline"
									onclick={() => resolveAccountAndNavigate(transaction.receiver_id, goto)}
								>
									<b>{transaction.receiver_name}</b>
								</button>
								{#if transaction.notes?.type === 'TillPayment'}
									using Till
									<CopyableValue
										value={String(transaction.notes.data.till_number)}
										label="Till number"
									/>
								{/if}
								on {date} at {time}. New M-PESA balance is {newBalance}. Transaction cost, {cost}
							{:else if transaction.transaction_type === TransactionType.Withdraw}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								withdrawn at {transaction.sender_name || 'Agent'} on {date} at {time}. New M-PESA
								balance is {newBalance}. Transaction cost, {cost}
							{:else if transaction.transaction_type === TransactionType.Reversal && direction === 'Inflow'}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								reversed from
								<button
									class="cursor-pointer hover:underline"
									onclick={() => resolveAccountAndNavigate(transaction.sender_id || 0, goto)}
								>
									<b>{transaction.sender_name}</b>
								</button>
								on {date} at {time}. New M-PESA balance is {newBalance}.
							{:else if transaction.transaction_type === TransactionType.Reversal && direction === 'Outflow'}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								reversed to
								<button
									class="cursor-pointer hover:underline"
									onclick={() => resolveAccountAndNavigate(transaction.receiver_id, goto)}
								>
									<b>{transaction.receiver_name}</b>
								</button>
								on {date} at {time}. New M-PESA balance is {newBalance}. Transaction cost, {cost}
							{:else}
								<CopyableValue value={transactionId} label="Transaction code" class="font-bold" />
								Confirmed.
								<b>{amount}</b>
								transaction on {date} at {time}. Transaction ID:
								<CopyableValue
									value={transaction.transaction_id}
									label="Transaction code"
									class="font-bold"
								/>.
								Transaction cost, {cost}
							{/if}
						</p>
						<div class="mt-1 text-right text-xs font-medium">
							{formatTransactionAmount(transaction.amount)}
						</div>
					</div>
				</div>
			{/each}
		{:else}
			<div class="flex h-full flex-col items-center justify-center text-muted-foreground">
				<MessageSquare size={48} class="mb-4" />
				<p class="text-lg font-medium">No transactions yet</p>
				<p class="text-sm">This user hasn't made any transactions.</p>
			</div>
		{/if}
	</ScrollArea>
</div>

<style>
	.message-in {
		animation: message-in 280ms cubic-bezier(0.22, 1, 0.36, 1);
		transform-origin: bottom center;
	}

	@keyframes message-in {
		from {
			opacity: 0;
			transform: translateY(14px) scale(0.96);
		}
		to {
			opacity: 1;
			transform: translateY(0) scale(1);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.message-in {
			animation: none;
		}
	}
</style>
