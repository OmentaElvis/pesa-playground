<script lang="ts">
	import { createEventDispatcher } from 'svelte';
	import { Dialog, DialogContent, DialogHeader, DialogTitle } from '$lib/components/ui/dialog';
	import { Button } from '$lib/components/ui/button';
	import { Badge } from '$lib/components/ui/badge';
	import { Input } from '$lib/components/ui/input';
	import { Label } from '$lib/components/ui/label';
	import { RadioGroup, RadioGroupItem } from '$lib/components/ui/radio-group';
	import { CheckCircle, XCircle, Timer, X, Store, WifiOff, TriangleAlert } from 'lucide-svelte';
	import { formatAmount } from '$lib/utils';
	import type { PendingB2bExpressPrompt } from '$lib/api';

	export let prompt: PendingB2bExpressPrompt | null = null;
	export let open = false;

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

<Dialog bind:open>
	<DialogContent class="max-h-[90vh] max-w-4xl overflow-y-auto">
		<DialogHeader>
			<DialogTitle class="flex items-center gap-2">
				<div>
					<div class="flex gap-2">
						<Store class="h-5 w-5 text-primary" />
						B2B Express Checkout: Pay
						<span class="text-md text-orange-500">{formatAmount(prompt?.amount ?? 0)}</span>
					</div>
					<div class="bg-muted px-2">
						<code class="font-mono text-xs font-light">{prompt?.request_ref_id}</code>
					</div>
				</div>
			</DialogTitle>
		</DialogHeader>

		<div class="space-y-6">
			<div class="grid grid-cols-1 gap-4 p-4 md:grid-cols-2">
				<div class="space-y-2">
					<Label class="text-sm font-medium text-muted-foreground">Paying Merchant</Label>
					<p class="font-semibold">{prompt?.merchant_business_name}</p>
					<p class="text-sm text-muted-foreground">Till {prompt?.merchant_till_number}</p>
				</div>
				<div class="space-y-2">
					<Label class="text-sm font-medium text-muted-foreground">Vendor</Label>
					<Badge variant="default" class="capitalize">{prompt?.vendor_name}</Badge>
					<p class="mt-1 text-sm text-muted-foreground">
						Paybill {prompt?.vendor_paybill_number}
					</p>
				</div>
				<div class="space-y-2">
					<Label class="text-sm font-medium text-muted-foreground">Amount</Label>
					<p class="font-semibold text-green-600">
						{formatAmount(prompt?.amount ?? 0)}
					</p>
				</div>
				<div class="space-y-2">
					<Label class="text-sm font-medium text-muted-foreground">Payment Reference</Label>
					<p class="font-semibold">{prompt?.payment_reference}</p>
				</div>
			</div>

			<h2 class="text-lg">Operator Response</h2>
			<RadioGroup bind:value={selectedAction} class="space-y-3 bg-muted p-4">
				{#each actionOptions as option}
					<div class="flex space-x-2">
						<RadioGroupItem value={option.id} id={option.id} />
						<Label for={option.id} class="flex-1 cursor-pointer">
							<div class="flex items-start gap-3 transition-colors hover:bg-muted/50">
								<div class="mt-0.5">
									<svelte:component this={option.icon} class="h-5 w-5 text-muted-foreground" />
								</div>
								<div class="flex-1">
									<div class="font-medium">{option.label}</div>
									<div class="mt-1 text-sm text-muted-foreground">{option.description}</div>
								</div>
							</div>
						</Label>
					</div>
				{/each}
			</RadioGroup>

			{#if selectedAction === 'accept'}
				<div class="grid grid-cols-1 gap-4 rounded-md border p-4 md:grid-cols-2">
					<div class="space-y-2">
						<Label for="b2b-express-operator-id">Operator ID</Label>
						<Input id="b2b-express-operator-id" bind:value={operatorId} />
					</div>
					<div class="space-y-2">
						<Label for="b2b-express-pin">PIN</Label>
						<Input id="b2b-express-pin" type="password" bind:value={pin} />
					</div>
				</div>
			{/if}
		</div>

		<div class="flex justify-end gap-2 border-t pt-4">
			<Button variant="outline" onclick={handleCancel}>Cancel</Button>
			<Button onclick={handleSubmit} class="gap-2">
				<Store class="h-4 w-4" />
				Simulate Response
			</Button>
		</div>
	</DialogContent>
</Dialog>
