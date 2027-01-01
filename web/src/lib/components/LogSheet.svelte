<script lang="ts">
	import { Sheet, SheetContent, SheetHeader, SheetTitle } from '$lib/components/ui/sheet';
	import { Badge } from '$lib/components/ui/badge';
	import { Button } from '$lib/components/ui/button';
	import { Separator } from '$lib/components/ui/separator';
	import CopyableValue from '$lib/components/CopyableValue.svelte';
	import {
		ArrowRight,
		Building2,
		Calendar,
		CheckCircle2,
		Clock3,
		Database,
		Globe,
		Info,
		ListTodo,
		LoaderCircle,
		ReceiptText,
		RefreshCw,
		Users,
		Webhook,
		XCircle
	} from 'lucide-svelte';
	import { getApiLogDetails, type ApiLog, type ApiLogDetail } from '$lib/api';
	import { formatAmount, formatPhoneNumber } from '$lib/utils';
	import SvelteMarkdown from 'svelte-markdown';
	import errorHelp from '$lib/errorhelp';

	interface ParsedRequestResponse {
		headers?: Record<string, string>;
		body?: unknown;
	}

	type TimelineStatus = 'success' | 'failed' | 'pending' | 'neutral';

	interface TimelineItem {
		key: string;
		kind: 'request' | 'response' | 'task' | 'transaction' | 'callback';
		title: string;
		description: string;
		timestamp?: string | null;
		status: TimelineStatus;
		order: number;
	}

	export let log: ApiLog;
	export let open: boolean = false;

	let detail: ApiLogDetail | null = null;
	let detailLoading = false;
	let detailError = '';
	let loadedLogId: string | null = null;

	$: if (open && log?.id && loadedLogId !== log.id) {
		loadedLogId = log.id;
		void loadDetails(log.id);
	}

	async function loadDetails(logId: string) {
		detailLoading = true;
		detailError = '';
		detail = null;
		try {
			const value = await getApiLogDetails(logId);
			if (loadedLogId === logId) {
				detail = value;
			}
		} catch (error) {
			if (loadedLogId === logId) {
				detailError = error instanceof Error ? error.message : String(error);
			}
		} finally {
			if (loadedLogId === logId) {
				detailLoading = false;
			}
		}
	}

	const requestTypeLabels: Record<string, string> = {
		StkPush: 'STK Push',
		StkPushQuery: 'STK Push Query',
		C2bRegisterUrl: 'C2B Register URL',
		C2bSimulation: 'C2B Payment Simulation',
		B2bPayment: 'B2B Payment Request',
		B2bExpressCheckout: 'B2B Express Checkout',
		B2cPayment: 'B2C Payment Request',
		TaxRemittance: 'Tax Remittance',
		BalanceQuery: 'Balance Query',
		C2bLipa: 'C2B Lipa',
		Oauth: 'OAuth',
		TransactionStatus: 'Transaction Status',
		DynamicQr: 'Dynamic QR',
		Reversal: 'Reversal',
		Other: 'Other'
	};

	const transactionTypeLabels: Record<string, string> = {
		paybill: 'Paybill',
		buy_goods: 'Buy Goods',
		send_money: 'Send Money',
		airtime: 'Airtime',
		reversal: 'Reversal',
		withdraw: 'Withdraw',
		deposit: 'Deposit',
		charge_settlement: 'Charge Settlement',
		revenue_sweep: 'Revenue Sweep',
		topup_utility: 'Top Up Utility',
		disbursment: 'B2C Disbursement',
		b2b_payment: 'B2B Payment',
		b2b_express_checkout: 'B2B Express Checkout',
		tax_remittance: 'Tax Remittance'
	};

	const formatTimestamp = (date?: string | null) => {
		if (!date) return 'Not recorded';
		return new Date(date).toLocaleString(undefined, {
			dateStyle: 'medium',
			timeStyle: 'medium'
		});
	};

	const formatTimeOnly = (date?: string | null) => {
		if (!date) return '';
		return new Date(date).toLocaleTimeString(undefined, {
			hour: '2-digit',
			minute: '2-digit',
			second: '2-digit'
		});
	};

	const formatDuration = (duration?: number) => {
		if (duration === undefined || duration === null) return 'Unknown duration';
		if (duration < 1000) return `${duration} ms`;
		return `${(duration / 1000).toFixed(2)} s`;
	};

	const parseJsonSafely = (jsonString?: string | null): ParsedRequestResponse | null => {
		if (!jsonString) return null;
		try {
			return JSON.parse(jsonString);
		} catch (e) {
			console.warn('Failed to parse JSON:', e);
			return null;
		}
	};

	$: parsedRequest = parseJsonSafely(log.request_body);
	$: parsedResponse = parseJsonSafely(log.response_body);

	const getStatusColor = (status: number) => {
		if (status >= 200 && status < 300) return 'text-green-600';
		if (status >= 300 && status < 400) return 'text-yellow-600';
		if (status >= 400 && status < 500) return 'text-orange-600';
		if (status >= 500) return 'text-red-600';
		return 'text-gray-600';
	};

	const getMethodColor = (method: string) => {
		switch (method.toLowerCase()) {
			case 'get':
				return 'bg-blue-100 text-blue-800';
			case 'post':
				return 'bg-green-100 text-green-800';
			case 'put':
				return 'bg-yellow-100 text-yellow-800';
			case 'patch':
				return 'bg-purple-100 text-purple-800';
			case 'delete':
				return 'bg-red-100 text-red-800';
			default:
				return 'bg-gray-100 text-gray-800';
		}
	};

	const formatBody = (body: unknown): string => {
		if (typeof body === 'string') {
			try {
				return JSON.stringify(JSON.parse(body), null, 2);
			} catch {
				return body;
			}
		}
		return JSON.stringify(body, null, 2);
	};

	function humanizeLabel(value?: string | null): string {
		if (!value) return 'Unknown';
		return value
			.replace(/([a-z0-9])([A-Z])/g, '$1 $2')
			.replace(/_/g, ' ')
			.replace(/\b\w/g, (char) => char.toUpperCase());
	}

	function requestTypeLabel(value?: string | null): string {
		if (!value) return 'Unknown request';
		return requestTypeLabels[value] ?? humanizeLabel(value);
	}

	function transactionTypeLabel(value?: string | null): string {
		if (!value) return 'Unknown transaction';
		return transactionTypeLabels[value] ?? humanizeLabel(value);
	}

	function requestStatusType(status?: string | null): TimelineStatus {
		switch (status) {
			case 'Completed':
				return 'success';
			case 'Failed':
				return 'failed';
			case 'Pending':
				return 'pending';
			default:
				return 'neutral';
		}
	}

	function transactionStatusType(status?: string | null): TimelineStatus {
		switch (status) {
			case 'completed':
				return 'success';
			case 'failed':
				return 'failed';
			case 'pending':
				return 'pending';
			default:
				return 'neutral';
		}
	}

	function callbackStatusType(status?: string | null): TimelineStatus {
		switch (status) {
			case 'Delivered':
				return 'success';
			case 'Failed':
				return 'failed';
			case 'Pending':
				return 'pending';
			default:
				return 'neutral';
		}
	}

	function timelineIcon(status: TimelineStatus) {
		switch (status) {
			case 'success':
				return CheckCircle2;
			case 'failed':
				return XCircle;
			case 'pending':
				return Clock3;
			default:
				return Info;
		}
	}

	function timelineIconClass(status: TimelineStatus): string {
		switch (status) {
			case 'success':
				return 'text-green-600';
			case 'failed':
				return 'text-destructive';
			case 'pending':
				return 'text-orange-500';
			default:
				return 'text-muted-foreground';
		}
	}

	function timelineCardClass(status: TimelineStatus): string {
		switch (status) {
			case 'success':
				return 'bg-green-500/[0.07]';
			case 'failed':
				return 'bg-destructive/[0.07]';
			case 'pending':
				return 'bg-orange-500/[0.07]';
			default:
				return 'bg-muted/40';
		}
	}

	function statusBadgeClass(status: TimelineStatus): string {
		switch (status) {
			case 'success':
				return 'border-green-500/40 text-green-700 dark:text-green-400';
			case 'failed':
				return 'border-destructive/50 text-destructive';
			case 'pending':
				return 'border-orange-500/40 text-orange-600 dark:text-orange-400';
			default:
				return '';
		}
	}

	function partyIcon(kind: string) {
		return kind === 'user' ? Users : Building2;
	}

	function partySubtitle(party: ApiLogDetail['parties'][number]): string {
		if (party.kind === 'user') return 'Sandbox user';
		if (party.kind === 'business') {
			return party.account_type
				? `Business · ${humanizeLabel(party.account_type)} account`
				: 'Business';
		}
		return party.account_type ? humanizeLabel(party.account_type) : 'Account';
	}

	function partyHref(party: ApiLogDetail['parties'][number]): string | null {
		if (party.kind === 'user' && party.account_id != null) {
			return `/users/${party.account_id}`;
		}
		if (party.kind === 'business') {
			const businessId = party.business_id ?? party.id;
			return businessId != null ? `/businesses/${businessId}` : null;
		}
		return party.account_id != null ? `/accounts/${party.account_id}` : null;
	}

	function partyForAccount(accountId?: number | null) {
		if (accountId === null || accountId === undefined) return null;
		return detail?.parties.find((party) => party.account_id === accountId) ?? null;
	}

	function buildTimeline(log: ApiLog, detail: ApiLogDetail | null): TimelineItem[] {
		const items: TimelineItem[] = [];
		const request = detail?.request ?? null;

		items.push({
			key: 'request',
			kind: 'request',
			title: 'Request received',
			description: request
				? `${requestTypeLabel(request.request_type)} · ${humanizeLabel(request.source_type)}`
				: `${log.method} ${log.path}`,
			timestamp: request?.created_at ?? log.created_at,
			status: request ? requestStatusType(request.request_status) : 'neutral',
			order: 0
		});

		items.push({
			key: 'response',
			kind: 'response',
			title: 'Response sent',
			description: `HTTP ${log.status_code} · ${formatDuration(log.duration)}${log.error_desc ? ` · ${log.error_desc}` : ''}`,
			timestamp: request?.completed_at ?? log.created_at,
			status: log.status_code < 400 ? 'success' : 'failed',
			order: 1
		});

		(detail?.tasks ?? []).forEach((task, index) => {
			items.push({
				key: `task-${task.id}`,
				kind: 'task',
				title:
					task.status === 'failed'
						? 'Task failed'
						: task.status === 'pending'
							? 'Task queued'
							: 'Task completed',
				description: `${transactionTypeLabel(task.transaction_type)} · ${formatAmount(task.amount / 100)}`,
				timestamp: task.updated_at ?? task.created_at,
				status: transactionStatusType(task.status),
				order: 10 + index
			});
		});

		(detail?.transactions ?? []).forEach((transaction, index) => {
			items.push({
				key: `transaction-${transaction.id}`,
				kind: 'transaction',
				title: `Transaction ${humanizeLabel(transaction.status)}`,
				description: `${formatAmount(transaction.amount / 100)} · ${transactionTypeLabel(transaction.transaction_type)} · ${transaction.id}`,
				timestamp: transaction.updated_at ?? transaction.created_at,
				status: transactionStatusType(transaction.status),
				order: 20 + index
			});
		});

		(detail?.callbacks ?? []).forEach((callback, index) => {
			items.push({
				key: `callback-${callback.id}`,
				kind: 'callback',
				title: `Callback ${humanizeLabel(callback.status)}`,
				description: `${humanizeLabel(callback.callback_type)} → ${callback.callback_url}`,
				timestamp: callback.updated_at ?? callback.created_at,
				status: callbackStatusType(callback.status),
				order: 30 + index
			});
		});

		return items.sort((left, right) => {
			const leftTime = left.timestamp ? new Date(left.timestamp).getTime() : 0;
			const rightTime = right.timestamp ? new Date(right.timestamp).getTime() : 0;
			if (leftTime !== rightTime) return leftTime - rightTime;
			return left.order - right.order;
		});
	}

	$: timeline = buildTimeline(log, detail);
	$: finalTransaction =
		detail && detail.transactions.length > 0
			? detail.transactions[detail.transactions.length - 1]
			: null;

	export const openSheet = () => {
		open = true;
	};
</script>

<Sheet bind:open>
	<SheetContent
		class="mt-[36px] h-[calc(100vh-36px)] w-full overflow-y-auto p-0 pb-[92px] sm:w-[92vw] sm:max-w-[1000px]"
	>
		<div class="sticky top-0 z-10 border-b bg-background/95 px-6 py-5 pr-14 backdrop-blur-sm">
			<SheetHeader>
				<SheetTitle class="flex flex-col gap-2.5 text-left">
					<div class="flex flex-wrap items-center gap-2">
						<Badge variant="outline" class={getMethodColor(log.method)}>
							{log.method}
						</Badge>
						<Badge variant="outline" class={getStatusColor(log.status_code)}>
							{log.status_code}
						</Badge>
						<span class="text-xs font-normal text-muted-foreground">
							{formatDuration(log.duration)}
						</span>
					</div>
					<CopyableValue
						value={log.path}
						label="Endpoint path"
						showIcon
						class="text-left font-mono text-base font-semibold break-all"
					>
						{log.path}
					</CopyableValue>
					<div
						class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs font-normal text-muted-foreground"
					>
						<span class="flex items-center gap-1">
							<Calendar class="h-3.5 w-3.5" />
							{formatTimestamp(log.created_at)}
						</span>
						<span class="flex items-center gap-1">
							<Database class="h-3.5 w-3.5" />
							<CopyableValue value={log.id} label="Request ID" showIcon class="font-mono text-xs">
								<code class="font-mono">{log.id}</code>
							</CopyableValue>
						</span>
						<span class="flex items-center gap-1">
							<Globe class="h-3.5 w-3.5" />
							Project #{log.project_id}
						</span>
					</div>
				</SheetTitle>
			</SheetHeader>
		</div>

		<div class="space-y-8 px-6 py-6">
			{#if detailLoading && !detail}
				<div class="flex items-center gap-2 text-sm text-muted-foreground">
					<LoaderCircle class="h-4 w-4 animate-spin" />
					Loading request story...
				</div>
			{/if}

			{#if detailError}
				<div
					class="border-l-2 border-destructive bg-destructive/5 px-3 py-2 text-sm text-destructive"
				>
					Failed to load linked request details: {detailError}
				</div>
			{/if}

			{#if detail?.request}
				<div
					class="grid grid-cols-2 gap-x-6 gap-y-4 rounded-xl border border-border/70 bg-muted/20 px-4 py-4 lg:grid-cols-4"
				>
					<div class="min-w-0">
						<div class="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">
							Request type
						</div>
						<div class="mt-1 text-sm font-semibold">
							{requestTypeLabel(detail.request.request_type)}
						</div>
						<div class="mt-0.5 text-xs text-muted-foreground">
							{humanizeLabel(detail.request.source_type)}
						</div>
					</div>
					<div class="min-w-0">
						<div class="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">
							Lifecycle
						</div>
						<div class="mt-1">
							<Badge
								variant="outline"
								class={statusBadgeClass(requestStatusType(detail.request.request_status))}
							>
								{humanizeLabel(detail.request.request_status)}
							</Badge>
						</div>
						<div class="mt-0.5 text-xs text-muted-foreground">
							{#if detail.request.completed_at}
								Completed {formatTimestamp(detail.request.completed_at)}
							{:else}
								Still in progress
							{/if}
						</div>
					</div>
					<div class="min-w-0">
						<div class="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">
							Duration
						</div>
						<div class="mt-1 text-sm font-semibold">{formatDuration(log.duration)}</div>
						<div class="mt-0.5 text-xs text-muted-foreground">
							Started {formatTimestamp(detail.request.started_at ?? detail.request.created_at)}
						</div>
					</div>
					<div class="min-w-0">
						<div class="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">
							Final transaction
						</div>
						{#if finalTransaction}
							<div class="mt-1">
								<Badge
									variant="outline"
									class={statusBadgeClass(transactionStatusType(finalTransaction.status))}
								>
									{humanizeLabel(finalTransaction.status)}
								</Badge>
							</div>
							<div class="mt-0.5 text-xs break-all text-muted-foreground">
								{formatAmount(finalTransaction.amount / 100)} ·{' '}
								<CopyableValue
									value={finalTransaction.id}
									label="Transaction ID"
									showIcon
									class="font-mono text-xs"
								>
									{finalTransaction.id}
								</CopyableValue>
							</div>
						{:else}
							<div class="mt-1 text-sm text-muted-foreground">No transaction linked</div>
						{/if}
					</div>
				</div>
			{/if}

			{#if log.error_desc}
				<div class="flex items-start gap-3 text-sm">
					<Info class="mt-0.5 h-4 w-4 shrink-0 text-muted-foreground" />
					<div>
						<div class="font-medium">What went wrong</div>
						<div class="mt-1 text-muted-foreground">
							<SvelteMarkdown source={errorHelp[log.error_desc] || log.error_desc} />
						</div>
					</div>
				</div>
			{/if}

			<section class="space-y-3">
				<div class="flex flex-wrap items-center justify-between gap-2">
					<div>
						<h3 class="text-base font-semibold">Request story</h3>
						<p class="text-xs text-muted-foreground">
							From HTTP request to final ledger and callback outcome
						</p>
					</div>
					<Button
						variant="outline"
						size="sm"
						onclick={() => loadDetails(log.id)}
						disabled={detailLoading}
					>
						<RefreshCw class="h-3.5 w-3.5 {detailLoading ? 'animate-spin' : ''}" />
						Refresh
					</Button>
				</div>
				<div class="overflow-x-auto pb-2">
					<div class="flex min-w-max items-center">
						{#each timeline as item, index (item.key)}
							<div class="flex items-center">
								<div class="w-56 rounded-lg p-3 {timelineCardClass(item.status)}">
									<div class="flex items-center justify-between gap-2">
										<div class="flex items-center gap-1.5">
											<svelte:component
												this={timelineIcon(item.status)}
												class="h-4 w-4 {timelineIconClass(item.status)}"
											/>
											<span
												class="text-[10px] font-semibold tracking-wider text-muted-foreground uppercase"
											>
												{item.kind}
											</span>
										</div>
										{#if item.timestamp}
											<span class="text-[10px] text-muted-foreground">
												{formatTimeOnly(item.timestamp)}
											</span>
										{/if}
									</div>
									<div class="mt-2 text-sm leading-tight font-semibold">{item.title}</div>
									<div class="mt-1 text-xs leading-snug break-words text-muted-foreground">
										{item.description}
									</div>
								</div>
								{#if index < timeline.length - 1}
									<div class="mx-1.5 flex shrink-0 items-center">
										<div class="h-px w-5 bg-border"></div>
										<ArrowRight class="h-3.5 w-3.5 text-muted-foreground" />
									</div>
								{/if}
							</div>
						{/each}
					</div>
				</div>
			</section>

			{#if detail && detail.parties.length > 0}
				<section class="space-y-3">
					<h3 class="text-base font-semibold">Parties involved</h3>
					<div class="divide-y overflow-hidden rounded-xl border border-border/70 bg-card">
						{#each detail.parties as party, index (`${party.kind}-${party.account_id ?? party.short_code ?? party.phone ?? index}`)}
							{@const href = partyHref(party)}
							<div
								class="flex flex-col gap-3 px-4 py-3.5 transition-colors hover:bg-muted/30 sm:flex-row sm:items-center sm:justify-between"
							>
								<div class="flex min-w-0 items-center gap-3">
									<span
										class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-muted"
									>
										<svelte:component
											this={partyIcon(party.kind)}
											class="h-4 w-4 text-muted-foreground"
										/>
									</span>
									<div class="min-w-0">
										<div class="flex items-center gap-2">
											{#if href}
												<a
													{href}
													class="truncate text-sm font-semibold text-foreground underline-offset-4 hover:text-primary hover:underline"
												>
													{party.name}
												</a>
											{:else}
												<span class="truncate text-sm font-semibold">{party.name}</span>
											{/if}
											{#if party.disabled}
												<Badge variant="outline" class="border-destructive/40 text-destructive">
													Disabled
												</Badge>
											{/if}
										</div>
										<div class="mt-0.5 text-xs text-muted-foreground">
											{partySubtitle(party)}
										</div>
									</div>
								</div>
								<div class="flex flex-wrap gap-x-5 gap-y-2 pl-12 text-xs sm:justify-end sm:pl-0">
									{#if party.phone}
										<div>
											<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
												Phone
											</div>
											<CopyableValue
												value={party.phone}
												label="Phone number"
												showIcon
												class="font-mono text-xs"
											>
												{formatPhoneNumber(party.phone)}
											</CopyableValue>
										</div>
									{/if}
									{#if party.short_code}
										<div>
											<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
												Short code
											</div>
											<CopyableValue
												value={party.short_code}
												label="Short code"
												showIcon
												class="font-mono text-xs"
											>
												{party.short_code}
											</CopyableValue>
										</div>
									{/if}
									{#if party.account_id !== undefined && party.account_id !== null}
										<div>
											<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
												Account ID
											</div>
											<CopyableValue
												value={String(party.account_id)}
												label="Account ID"
												showIcon
												class="font-mono text-xs"
											>
												{party.account_id}
											</CopyableValue>
										</div>
									{/if}
									{#if party.balance !== undefined && party.balance !== null}
										<div>
											<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
												Balance
											</div>
											<span class="font-mono text-xs">{formatAmount(party.balance / 100)}</span>
										</div>
									{/if}
									{#if party.kind === 'business' && party.business_id}
										<div>
											<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
												Business ID
											</div>
											<CopyableValue
												value={String(party.business_id)}
												label="Business ID"
												showIcon
												class="font-mono text-xs"
											>
												{party.business_id}
											</CopyableValue>
										</div>
									{/if}
								</div>
							</div>
						{/each}
					</div>
				</section>
			{/if}

			{#if detail?.external_ids?.length}
				<section class="space-y-3">
					<h3 class="text-base font-semibold">External IDs</h3>
					<div class="flex flex-wrap gap-2">
						{#each detail.external_ids as externalId (externalId.id)}
							<div class="rounded-md bg-muted/50 px-2.5 py-1.5">
								<div class="text-[10px] font-medium tracking-wide text-muted-foreground uppercase">
									{humanizeLabel(externalId.id_type)}
								</div>
								<CopyableValue
									value={externalId.external_id}
									label={humanizeLabel(externalId.id_type)}
									showIcon
									class="block text-left font-mono text-xs"
								>
									<code class="block font-mono text-xs break-all">{externalId.external_id}</code>
								</CopyableValue>
							</div>
						{/each}
					</div>
				</section>
			{/if}

			{#if detail && detail.tasks.length > 0}
				<section class="space-y-3">
					<h3 class="text-base font-semibold">Tasks opened</h3>
					<div class="divide-y overflow-hidden rounded-xl border border-border/70 bg-card">
						{#each detail.tasks as task (task.id)}
							{@const sourceParty =
								task.source !== undefined && task.source !== null
									? partyForAccount(task.source)
									: null}
							{@const destinationParty = partyForAccount(task.destination)}
							<div class="space-y-3 px-4 py-3.5">
								<div class="flex flex-wrap items-center justify-between gap-2">
									<div class="flex flex-wrap items-center gap-2">
										<Badge
											variant="outline"
											class={statusBadgeClass(transactionStatusType(task.status))}
										>
											{humanizeLabel(task.status)}
										</Badge>
										<span class="text-sm font-medium">
											{transactionTypeLabel(task.transaction_type)}
										</span>
										<span class="text-sm text-muted-foreground">
											{formatAmount(task.amount / 100)}
										</span>
									</div>
									<CopyableValue
										value={task.id}
										label="Task ID"
										showIcon
										class="font-mono text-xs text-muted-foreground"
									>
										<code class="font-mono text-xs">{task.id}</code>
									</CopyableValue>
								</div>
								<div class="flex flex-wrap gap-x-6 gap-y-2 text-xs">
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Transaction ID
										</div>
										<CopyableValue
											value={task.transaction_id}
											label="Transaction ID"
											showIcon
											class="font-mono text-xs"
										>
											{task.transaction_id}
										</CopyableValue>
									</div>
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Accounts
										</div>
										<span class="text-xs">
											{#if task.source !== undefined && task.source !== null}
												{#if sourceParty && partyHref(sourceParty)}
													<a
														href={partyHref(sourceParty)}
														class="hover:text-primary hover:underline"
													>
														{sourceParty.name}
													</a>
												{:else}
													{sourceParty?.name ?? task.source}
												{/if}
											{:else}
												System
											{/if}
											<span class="mx-1 text-muted-foreground">→</span>
											{#if destinationParty && partyHref(destinationParty)}
												<a
													href={partyHref(destinationParty)}
													class="hover:text-primary hover:underline"
												>
													{destinationParty.name}
												</a>
											{:else}
												{destinationParty?.name ?? task.destination}
											{/if}
										</span>
									</div>
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Created
										</div>
										<span class="text-muted-foreground">{formatTimestamp(task.created_at)}</span>
									</div>
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Scheduled
										</div>
										<span class="text-muted-foreground">
											{formatTimestamp(task.process_after)}
										</span>
									</div>
								</div>
								{#if task.error}
									<p class="text-xs text-destructive">{task.error}</p>
								{/if}
							</div>
						{/each}
					</div>
				</section>
			{/if}

			{#if detail && detail.transactions.length > 0}
				<section class="space-y-3">
					<h3 class="text-base font-semibold">Transactions</h3>
					<div class="divide-y overflow-hidden rounded-xl border border-border/70 bg-card">
						{#each detail.transactions as transaction (transaction.id)}
							{@const fromParty =
								transaction.from !== undefined && transaction.from !== null
									? partyForAccount(transaction.from)
									: null}
							{@const toParty = partyForAccount(transaction.to)}
							<div class="space-y-3 px-4 py-3.5">
								<div class="flex flex-wrap items-center justify-between gap-2">
									<div class="flex flex-wrap items-center gap-2">
										<Badge
											variant="outline"
											class={statusBadgeClass(transactionStatusType(transaction.status))}
										>
											{humanizeLabel(transaction.status)}
										</Badge>
										<span class="text-sm font-medium">
											{transactionTypeLabel(transaction.transaction_type)}
										</span>
										<span class="text-sm font-semibold">
											{formatAmount(transaction.amount / 100)}
										</span>
										<span class="text-xs text-muted-foreground">
											Fee {formatAmount(transaction.fee / 100)}
										</span>
									</div>
									<CopyableValue
										value={transaction.id}
										label="Transaction ID"
										showIcon
										class="font-mono text-xs"
									>
										{transaction.id}
									</CopyableValue>
								</div>
								<div class="flex flex-wrap gap-x-6 gap-y-2 text-xs">
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Flow
										</div>
										<span>
											{#if transaction.from !== undefined && transaction.from !== null}
												{#if fromParty && partyHref(fromParty)}
													<a href={partyHref(fromParty)} class="hover:text-primary hover:underline">
														{fromParty.name}
													</a>
												{:else}
													{fromParty?.name ?? transaction.from}
												{/if}
											{:else}
												System
											{/if}
											<span class="mx-1 text-muted-foreground">→</span>
											{#if toParty && partyHref(toParty)}
												<a href={partyHref(toParty)} class="hover:text-primary hover:underline">
													{toParty.name}
												</a>
											{:else}
												{toParty?.name ?? transaction.to}
											{/if}
										</span>
									</div>
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Created
										</div>
										<span class="text-muted-foreground">
											{formatTimestamp(transaction.created_at)}
										</span>
									</div>
								</div>
								{#if transaction.notes}
									<details class="text-xs">
										<summary class="cursor-pointer text-muted-foreground">Notes</summary>
										<pre
											class="mt-2 overflow-auto rounded-md bg-muted/50 p-2 font-mono whitespace-pre-wrap">{formatBody(
												transaction.notes
											)}</pre>
									</details>
								{/if}
							</div>
						{/each}
					</div>
				</section>
			{/if}

			{#if detail && detail.callbacks.length > 0}
				<section class="space-y-3">
					<h3 class="text-base font-semibold">Callbacks</h3>
					<div class="divide-y overflow-hidden rounded-xl border border-border/70 bg-card">
						{#each detail.callbacks as callback (callback.id)}
							<div class="space-y-3 px-4 py-3.5">
								<div class="flex flex-wrap items-center justify-between gap-2">
									<div class="flex flex-wrap items-center gap-2">
										<Badge
											variant="outline"
											class={statusBadgeClass(callbackStatusType(callback.status))}
										>
											{humanizeLabel(callback.status)}
										</Badge>
										<span class="text-sm font-medium">
											{humanizeLabel(callback.callback_type)}
										</span>
										{#if callback.response_status}
											<span class="text-xs text-muted-foreground">
												HTTP {callback.response_status}
											</span>
										{/if}
									</div>
									<span class="text-xs text-muted-foreground">
										{formatTimestamp(callback.updated_at ?? callback.created_at)}
									</span>
								</div>
								<CopyableValue
									value={callback.callback_url}
									label="Callback URL"
									showIcon
									class="block text-left font-mono text-xs break-all text-muted-foreground"
								>
									{callback.callback_url}
								</CopyableValue>
								<div class="flex flex-wrap gap-x-6 gap-y-2 text-xs">
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Conversation ID
										</div>
										<CopyableValue
											value={callback.conversation_id}
											label="Conversation ID"
											showIcon
											class="font-mono text-xs"
										>
											{callback.conversation_id}
										</CopyableValue>
									</div>
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Originator ID
										</div>
										<CopyableValue
											value={callback.originator_id}
											label="Originator ID"
											showIcon
											class="font-mono text-xs"
										>
											{callback.originator_id}
										</CopyableValue>
									</div>
									<div>
										<div class="text-[10px] tracking-wide text-muted-foreground uppercase">
											Transaction ID
										</div>
										{#if callback.transaction_id}
											<CopyableValue
												value={callback.transaction_id}
												label="Transaction ID"
												showIcon
												class="font-mono text-xs"
											>
												{callback.transaction_id}
											</CopyableValue>
										{:else}
											<span class="text-muted-foreground">Not set</span>
										{/if}
									</div>
								</div>
								{#if callback.error}
									<p class="text-xs text-destructive">{callback.error}</p>
								{/if}
								<details class="text-xs">
									<summary class="cursor-pointer text-muted-foreground">Payload</summary>
									<pre
										class="mt-2 max-h-64 overflow-auto rounded-md bg-muted/50 p-2 font-mono whitespace-pre-wrap">{formatBody(
											callback.payload
										)}</pre>
								</details>
							</div>
						{/each}
					</div>
				</section>
			{/if}

			<Separator />

			<section class="space-y-3">
				<h3 class="text-base font-semibold">HTTP exchange</h3>
				<div
					class="grid grid-cols-1 overflow-hidden rounded-xl border border-border/70 bg-card lg:grid-cols-2"
				>
					<div class="min-w-0 space-y-4 p-4">
						<h4 class="flex items-center gap-2 text-sm font-semibold">
							<span class="text-blue-600">→</span>
							Request
						</h4>

						{#if parsedRequest?.headers && Object.keys(parsedRequest.headers).length > 0}
							<div class="space-y-2">
								<div class="flex items-center justify-between gap-2">
									<div
										class="text-[10px] font-medium tracking-wide text-muted-foreground uppercase"
									>
										Headers
									</div>
									<CopyableValue
										value={JSON.stringify(parsedRequest.headers, null, 2)}
										label="Request headers"
										showIcon
										class="text-xs text-muted-foreground"
									>
										Copy
									</CopyableValue>
								</div>
								<div class="space-y-1 rounded-md bg-muted/40 p-3">
									{#each Object.entries(parsedRequest.headers) as [key, value]}
										<div class="flex flex-wrap gap-1 py-0.5 text-xs">
											<code class="rounded bg-background px-1.5 py-0.5 font-mono">{key}:</code>
											<span class="break-all">{value}</span>
										</div>
									{/each}
								</div>
							</div>
						{/if}

						{#if parsedRequest?.body}
							<div class="space-y-2">
								<div class="flex items-center justify-between gap-2">
									<div
										class="text-[10px] font-medium tracking-wide text-muted-foreground uppercase"
									>
										Body
									</div>
									<CopyableValue
										value={formatBody(parsedRequest.body)}
										label="Request body"
										showIcon
										class="text-xs text-muted-foreground"
									>
										Copy
									</CopyableValue>
								</div>
								<pre
									class="max-h-72 overflow-auto rounded-md bg-muted/40 p-3 font-mono text-xs whitespace-pre-wrap">{formatBody(
										parsedRequest.body
									)}</pre>
							</div>
						{:else}
							<p class="text-xs text-muted-foreground italic">No request body</p>
						{/if}
					</div>

					<div class="min-w-0 space-y-4 border-t p-4 lg:border-t-0 lg:border-l">
						<h4 class="flex items-center gap-2 text-sm font-semibold">
							<span class="text-green-600">←</span>
							Response
						</h4>

						{#if parsedResponse?.headers && Object.keys(parsedResponse.headers).length > 0}
							<div class="space-y-2">
								<div class="flex items-center justify-between gap-2">
									<div
										class="text-[10px] font-medium tracking-wide text-muted-foreground uppercase"
									>
										Headers
									</div>
									<CopyableValue
										value={JSON.stringify(parsedResponse.headers, null, 2)}
										label="Response headers"
										showIcon
										class="text-xs text-muted-foreground"
									>
										Copy
									</CopyableValue>
								</div>
								<div class="space-y-1 rounded-md bg-muted/40 p-3">
									{#each Object.entries(parsedResponse.headers) as [key, value]}
										<div class="flex flex-wrap gap-1 py-0.5 text-xs">
											<code class="rounded bg-background px-1.5 py-0.5 font-mono">{key}:</code>
											<span class="break-all">{value}</span>
										</div>
									{/each}
								</div>
							</div>
						{/if}

						{#if parsedResponse?.body}
							<div class="space-y-2">
								<div class="flex items-center justify-between gap-2">
									<div
										class="text-[10px] font-medium tracking-wide text-muted-foreground uppercase"
									>
										Body
									</div>
									<CopyableValue
										value={formatBody(parsedResponse.body)}
										label="Response body"
										showIcon
										class="text-xs text-muted-foreground"
									>
										Copy
									</CopyableValue>
								</div>
								<pre
									class="max-h-72 overflow-auto rounded-md bg-muted/40 p-3 font-mono text-xs whitespace-pre-wrap">{formatBody(
										parsedResponse.body
									)}</pre>
							</div>
						{:else}
							<p class="text-xs text-muted-foreground italic">No response body</p>
						{/if}
					</div>
				</div>
			</section>
		</div>
	</SheetContent>
</Sheet>
