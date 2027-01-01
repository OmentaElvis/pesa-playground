<script lang="ts">
	import { createEventDispatcher } from 'svelte';
	import { Dialog, DialogContent, DialogHeader, DialogTitle } from '$lib/components/ui/dialog';
	import { Button } from '$lib/components/ui/button';
	import { Badge } from '$lib/components/ui/badge';
	import { Label } from '$lib/components/ui/label';
	import { RadioGroup, RadioGroupItem } from '$lib/components/ui/radio-group';
	import { Phone, CheckCircle, XCircle, WifiOff, Timer, X, Smartphone } from 'lucide-svelte';
	import PromptTimeoutProgress from '$lib/components/PromptTimeoutProgress.svelte';
	import { formatAmount, formatPhoneNumber } from '$lib/utils';
	import type { PendingStkPrompt, User } from '$lib/api';

	export let prompt: PendingStkPrompt | null = null;
	export let user: User | null = null;
	export let open = false;
	export let timeoutSecs = 30;
	export let now = Date.now();

	const dispatch = createEventDispatcher();

	let selectedAction = 'correct_pin';
	let selectedCheckoutId: string | null = null;

	$: if (prompt && prompt.checkout_id !== selectedCheckoutId) {
		selectedCheckoutId = prompt.checkout_id;
		selectedAction = 'correct_pin';
	}

	const actionOptions = [
		{
			id: 'correct_pin',
			label: 'Correct PIN Entry',
			description: 'User enters correct PIN and transaction succeeds',
			icon: CheckCircle,
			variant: 'default'
		},
		{
			id: 'wrong_pin',
			label: 'Wrong PIN Entry',
			description: 'User enters incorrect PIN and transaction fails',
			icon: XCircle,
			variant: 'destructive'
		},
		{
			id: 'user_offline',
			label: 'User Offline/Unreachable',
			description: 'User phone is offline or unreachable',
			icon: WifiOff,
			variant: 'secondary'
		},
		{
			id: 'timeout',
			label: 'Transaction Timeout',
			description: 'User does not respond within time limit',
			icon: Timer,
			variant: 'outline'
		},
		{
			id: 'cancel',
			label: 'User Cancels',
			description: 'User cancels the transaction on their phone',
			icon: X,
			variant: 'secondary'
		}
	];

	function handleSubmit() {
		if (prompt) {
			dispatch('action', {
				action: selectedAction,
				checkout_id: prompt.checkout_id
			});
		}
	}

	function handleOpenChange(nextOpen: boolean) {
		open = nextOpen;
		if (!nextOpen && prompt) {
			dispatch('action', {
				action: 'timeout',
				checkout_id: prompt.checkout_id
			});
		}
	}

	function handleCancel() {
		if (prompt) {
			dispatch('action', {
				action: 'cancel',
				checkout_id: prompt.checkout_id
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
						<Smartphone class="h-5 w-5 shrink-0 text-primary" />
						<span>STK Push: Pay</span>
						<span class="text-md text-orange-500">{formatAmount(prompt?.amount ?? 0)}</span>
					</div>
					<div class="w-fit max-w-full rounded bg-muted px-2 py-1">
						<code class="block font-mono text-xs font-light break-all">{prompt?.checkout_id}</code>
					</div>
				</div>
			</DialogTitle>
			<PromptTimeoutProgress requestedAt={prompt?.requested_at} {timeoutSecs} {now} />
		</DialogHeader>

		<div class="min-h-0 flex-1 overflow-y-auto px-4 py-4 sm:px-6 sm:py-5">
			<div class="grid grid-cols-1 gap-4 lg:grid-cols-[minmax(0,18rem)_minmax(0,1fr)] lg:gap-6">
				<!-- Customer Information Card -->
				<section class="rounded-lg border bg-muted/30 p-4">
					<div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-1">
						<div class="min-w-0 space-y-2">
							<Label class="text-sm font-medium text-muted-foreground">Name</Label>
							<p class="font-semibold break-words">{user?.name ?? 'Loading...'}</p>
						</div>
						<div class="min-w-0 space-y-2">
							<Label class="text-sm font-medium text-muted-foreground">Phone Number</Label>
							<div class="flex items-center gap-2">
								<Phone class="h-4 w-4 shrink-0 text-green-600" />
								<span class="font-semibold break-all">
									{formatPhoneNumber(user?.phone ?? prompt?.user_phone ?? '')}
								</span>
							</div>
						</div>
						<div class="min-w-0 space-y-2">
							<Label class="text-sm font-medium text-muted-foreground">M-Pesa Balance</Label>
							<p class="font-semibold text-green-600">{formatAmount((user?.balance ?? 0) / 100)}</p>
						</div>
						<div class="min-w-0 space-y-2">
							<Label class="text-sm font-medium text-muted-foreground">Sending to</Label>
							<Badge
								variant="default"
								class="h-auto max-w-full break-words whitespace-normal capitalize"
							>
								{prompt?.business_name}
							</Badge>
						</div>
					</div>
				</section>

				<!-- Action Selection Card -->
				<section class="min-w-0 space-y-3">
					<h2 class="text-base font-semibold sm:text-lg">Response</h2>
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
				</section>
			</div>
		</div>

		<!-- Footer Actions -->
		<div
			class="flex shrink-0 flex-col-reverse gap-2 border-t bg-background px-4 py-3 sm:flex-row sm:justify-end sm:px-6 sm:py-4"
		>
			<Button variant="outline" onclick={handleCancel} class="w-full sm:w-auto">Cancel</Button>
			<Button onclick={handleSubmit} class="w-full gap-2 sm:w-auto">
				<Smartphone class="h-4 w-4" />
				Simulate Response
			</Button>
		</div>
	</DialogContent>
</Dialog>
