<script lang="ts">
	import { createEventDispatcher } from 'svelte';
	import { Dialog, DialogContent, DialogHeader, DialogTitle } from '$lib/components/ui/dialog';
	import { Button } from '$lib/components/ui/button';
	import { Badge } from '$lib/components/ui/badge';
	import { Input } from '$lib/components/ui/input';
	import { Label } from '$lib/components/ui/label';
	import { RadioGroup, RadioGroupItem } from '$lib/components/ui/radio-group';
	import { CheckCircle, XCircle, Timer, X, Store, WifiOff, TriangleAlert } from 'lucide-svelte';
	import PromptTimeoutProgress from '$lib/components/PromptTimeoutProgress.svelte';
	import { formatAmount } from '$lib/utils';
	import type { PendingB2bExpressPrompt } from '$lib/api';

	export let prompt: PendingB2bExpressPrompt | null = null;
	export let open = false;
	export let timeoutSecs = 30;
	export let now = Date.now();

	const dispatch = createEventDispatcher();

	let selectedAction = 'accept';
	let operatorId = 'admin';
	let pin = 'admin';
	let selectedRequestRefId: string | null = null;

	$: if (prompt && prompt.request_ref_id !== selectedRequestRefId) {
		selectedRequestRefId = prompt.request_ref_id;
		selectedAction = 'accept';
		operatorId = 'admin';
		pin = 'admin';
	}

	const actionOptions = [
		{
			id: 'accept',
			label: 'Accept Payment',
			description: 'Merchant operator authorizes the payment with operator ID and PIN',
			icon: CheckCircle
		},
		{
			id: 'cancel',
			label: 'Cancel',
			description: 'Merchant cancels the USSD transaction (4001)',
			icon: XCircle
		},
		{
			id: 'timeout',
			label: 'Timeout',
			description: 'Merchant does not respond before the prompt times out',
			icon: Timer
		},
		{
			id: 'missing_nominated_number',
			label: 'Missing Nominated Number',
			description: 'Simulate error 4104',
			icon: TriangleAlert
		},
		{
			id: 'merchant_kyc_fail',
			label: 'Merchant KYC Fail',
			description: 'Simulate error 4102',
			icon: TriangleAlert
		},
		{
			id: 'network_error',
			label: 'USSD Network Error',
			description: 'Simulate error 4201',
			icon: WifiOff
		},
		{
			id: 'ussd_exception',
			label: 'USSD Exception Error',
			description: 'Simulate error 4203',
			icon: TriangleAlert
		}
	];

	function handleSubmit() {
		if (prompt) {
			dispatch('action', {
				action: selectedAction,
				request_ref_id: prompt.request_ref_id,
				operator_id: operatorId,
				pin
			});
		}
	}

	function handleOpenChange(nextOpen: boolean) {
		open = nextOpen;
		if (!nextOpen && prompt) {
			dispatch('action', {
				action: 'timeout',
				request_ref_id: prompt.request_ref_id,
				operator_id: '',
				pin: ''
			});
		}
	}

	function handleCancel() {
		if (prompt) {
			dispatch('action', {
				action: 'cancel',
				request_ref_id: prompt.request_ref_id,
				operator_id: '',
				pin: ''
			});
		}
	}
</script>

<Dialog bind:open onOpenChange={handleOpenChange}>
	<DialogContent
		interactOutsideBehavior="ignore"
		class="flex max-h-[90dvh] w-[calc(100vw-1rem)] max-w-[calc(100vw-1rem)] flex-col gap-0 overflow-hidden p-0 sm:w-full sm:max-w-4xl"
	>
		<DialogHeader class="shrink-0 border-b px-4 py-4 sm:px-6 sm:py-5">
			<DialogTitle class="min-w-0">
				<div class="flex min-w-0 flex-col gap-2">
					<div class="flex flex-wrap items-center gap-2">
						<Store class="h-5 w-5 shrink-0 text-primary" />
						<span>B2B Express Checkout: Pay</span>
						<span class="text-md text-orange-500">{formatAmount(prompt?.amount ?? 0)}</span>
					</div>
					<div class="w-fit max-w-full rounded bg-muted px-2 py-1">
						<code class="block font-mono text-xs font-light break-all">
							{prompt?.request_ref_id}
						</code>
					</div>
				</div>
			</DialogTitle>
			<PromptTimeoutProgress requestedAt={prompt?.requested_at} {timeoutSecs} {now} />
		</DialogHeader>

		<div class="min-h-0 flex-1 overflow-y-auto px-4 py-4 sm:px-6 sm:py-5">
			<div class="grid grid-cols-1 gap-4 lg:grid-cols-[minmax(0,19rem)_minmax(0,1fr)] lg:gap-6">
				<section class="rounded-lg border bg-muted/30 p-4">
					<div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-1">
						<div class="min-w-0 space-y-1">
							<Label class="text-sm font-medium text-muted-foreground">Paying Merchant</Label>
							<p class="font-semibold break-words">{prompt?.merchant_business_name}</p>
							<p class="text-sm text-muted-foreground">
								Till {prompt?.merchant_till_number}
							</p>
						</div>
						<div class="min-w-0 space-y-1">
							<Label class="text-sm font-medium text-muted-foreground">Vendor</Label>
							<Badge
								variant="default"
								class="h-auto max-w-full break-words whitespace-normal capitalize"
							>
								{prompt?.vendor_name}
							</Badge>
							<p class="mt-1 text-sm text-muted-foreground">
								Paybill {prompt?.vendor_paybill_number}
							</p>
						</div>
						<div class="min-w-0 space-y-2">
							<Label class="text-sm font-medium text-muted-foreground">Amount</Label>
							<p class="font-semibold text-green-600">
								{formatAmount(prompt?.amount ?? 0)}
							</p>
						</div>
						<div class="min-w-0 space-y-2">
							<Label class="text-sm font-medium text-muted-foreground">Payment Reference</Label>
							<p class="font-semibold break-words">{prompt?.payment_reference}</p>
						</div>
					</div>
				</section>

				<section class="min-w-0 space-y-3">
					<h2 class="text-base font-semibold sm:text-lg">Operator Response</h2>
					<RadioGroup
						bind:value={selectedAction}
						class="grid-cols-1 gap-2 bg-muted/50 p-3 sm:grid-cols-2 sm:p-4"
					>
						{#each actionOptions as option}
							<div
								class="flex min-w-0 items-start gap-3 rounded-md border p-3 transition-colors"
								class:border-primary={selectedAction === option.id}
								class:bg-background={selectedAction === option.id}
							>
								<RadioGroupItem value={option.id} id={option.id} class="mt-0.5" />
								<Label for={option.id} class="min-w-0 flex-1 cursor-pointer">
									<div class="flex items-start gap-3">
										<svelte:component
											this={option.icon}
											class="mt-0.5 h-5 w-5 shrink-0 text-muted-foreground"
										/>
										<div class="min-w-0 flex-1">
											<div class="leading-tight font-medium">{option.label}</div>
											<div class="mt-1 text-sm leading-snug text-muted-foreground">
												{option.description}
											</div>
										</div>
									</div>
								</Label>
							</div>
						{/each}
					</RadioGroup>

					{#if selectedAction === 'accept'}
						<div class="grid grid-cols-1 gap-4 rounded-md border bg-muted/30 p-4 sm:grid-cols-2">
							<div class="min-w-0 space-y-2">
								<Label for="b2b-express-operator-id">Operator ID</Label>
								<Input id="b2b-express-operator-id" bind:value={operatorId} />
							</div>
							<div class="min-w-0 space-y-2">
								<Label for="b2b-express-pin">PIN</Label>
								<Input id="b2b-express-pin" type="password" bind:value={pin} />
							</div>
						</div>
					{/if}
				</section>
			</div>
		</div>

		<div
			class="flex shrink-0 flex-col-reverse gap-2 border-t bg-background px-4 py-3 sm:flex-row sm:justify-end sm:px-6 sm:py-4"
		>
			<Button variant="outline" onclick={handleCancel} class="w-full sm:w-auto">Cancel</Button>
			<Button onclick={handleSubmit} class="w-full gap-2 sm:w-auto">
				<Store class="h-4 w-4" />
				Simulate Response
			</Button>
		</div>
	</DialogContent>
</Dialog>
