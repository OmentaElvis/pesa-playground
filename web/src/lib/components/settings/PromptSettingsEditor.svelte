<script lang="ts">
	import { createEventDispatcher } from 'svelte';
	import { Input } from '$lib/components/ui/input';
	import { Label } from '$lib/components/ui/label';
	import * as Select from '$lib/components/ui/select';
	import type { B2bExpressPromptSettings, StkPromptSettings } from '$lib/api';
	import {
		b2bExpressPromptModes,
		defaultB2bExpressPromptSettings,
		defaultStkPromptSettings,
		getB2bExpressOperatorId,
		getB2bExpressPromptMode,
		getB2bExpressPromptPin,
		getStkPromptFailureMessage,
		getStkPromptMode,
		getStkPromptPin,
		setB2bExpressOperatorCredentials,
		setB2bExpressPromptMode,
		setStkPromptFailureMessage,
		setStkPromptMode,
		setStkPromptPin,
		stkPromptModes,
		type B2bExpressPromptMode,
		type StkPromptMode
	} from '$lib/prompts';

	export let kind: 'stk' | 'b2b';
	export let settings: StkPromptSettings | B2bExpressPromptSettings | null = null;

	const dispatch = createEventDispatcher<{
		change: StkPromptSettings | B2bExpressPromptSettings;
	}>();

	$: stkSettings = (settings as StkPromptSettings | null) ?? defaultStkPromptSettings();
	$: b2bSettings =
		(settings as B2bExpressPromptSettings | null) ?? defaultB2bExpressPromptSettings();
	$: stkMode = getStkPromptMode(stkSettings);
	$: b2bMode = getB2bExpressPromptMode(b2bSettings);
	$: timeoutSecs =
		kind === 'stk' ? (stkSettings.timeout_secs ?? 30) : (b2bSettings.timeout_secs ?? 30);
	$: delaySecs =
		kind === 'stk'
			? (stkSettings.auto_response_delay_secs ?? 0)
			: (b2bSettings.auto_response_delay_secs ?? 0);

	function updateStk(next: StkPromptSettings) {
		dispatch('change', next);
	}

	function updateB2b(next: B2bExpressPromptSettings) {
		dispatch('change', next);
	}

	function handleModeChange(value: string | undefined) {
		if (!value) return;
		if (kind === 'stk') {
			updateStk(setStkPromptMode(stkSettings, value as StkPromptMode));
		} else {
			updateB2b(setB2bExpressPromptMode(b2bSettings, value as B2bExpressPromptMode));
		}
	}

	function handleTimeoutChange(value: string) {
		const timeout_secs = Math.max(1, Number(value) || 30);
		if (kind === 'stk') {
			updateStk({ ...stkSettings, timeout_secs });
		} else {
			updateB2b({ ...b2bSettings, timeout_secs });
		}
	}

	function handleDelayChange(value: string) {
		const auto_response_delay_secs = Math.max(0, Number(value) || 0);
		if (kind === 'stk') {
			updateStk({ ...stkSettings, auto_response_delay_secs });
		} else {
			updateB2b({ ...b2bSettings, auto_response_delay_secs });
		}
	}
</script>

<div class="grid gap-4 md:grid-cols-2">
	<div class="space-y-2">
		<Label for={`${kind}-prompt-mode`}>Prompt behavior</Label>
		<Select.Root
			type="single"
			value={kind === 'stk' ? stkMode : b2bMode}
			onValueChange={handleModeChange}
		>
			<Select.Trigger id={`${kind}-prompt-mode`} class="w-full">
				{kind === 'stk'
					? stkPromptModes.find((entry) => entry.value === stkMode)?.label
					: b2bExpressPromptModes.find((entry) => entry.value === b2bMode)?.label}
			</Select.Trigger>
			<Select.Content>
				{#if kind === 'stk'}
					{#each stkPromptModes as option}
						<Select.Item value={option.value}>{option.label}</Select.Item>
					{/each}
				{:else}
					{#each b2bExpressPromptModes as option}
						<Select.Item value={option.value}>{option.label}</Select.Item>
					{/each}
				{/if}
			</Select.Content>
		</Select.Root>
	</div>

	<div class="space-y-2">
		<Label for={`${kind}-prompt-timeout`}>Prompt timeout (seconds)</Label>
		<Input
			id={`${kind}-prompt-timeout`}
			type="number"
			min="1"
			value={timeoutSecs}
			onchange={(event) => handleTimeoutChange(event.currentTarget.value)}
		/>
	</div>

	<div class="space-y-2">
		<Label for={`${kind}-prompt-delay`}>Auto-response delay (seconds)</Label>
		<Input
			id={`${kind}-prompt-delay`}
			type="number"
			min="0"
			value={delaySecs}
			onchange={(event) => handleDelayChange(event.currentTarget.value)}
		/>
	</div>

	{#if kind === 'stk' && stkMode === 'accepted'}
		<div class="space-y-2">
			<Label for="stk-prompt-pin">Default user PIN</Label>
			<Input
				id="stk-prompt-pin"
				value={getStkPromptPin(stkSettings)}
				onchange={(event) => updateStk(setStkPromptPin(stkSettings, event.currentTarget.value))}
			/>
		</div>
	{/if}

	{#if kind === 'stk' && stkMode === 'failed'}
		<div class="space-y-2">
			<Label for="stk-prompt-failure">Default failure message</Label>
			<Input
				id="stk-prompt-failure"
				value={getStkPromptFailureMessage(stkSettings)}
				onchange={(event) =>
					updateStk(setStkPromptFailureMessage(stkSettings, event.currentTarget.value))}
			/>
		</div>
	{/if}

	{#if kind === 'b2b' && b2bMode === 'accepted'}
		<div class="space-y-2">
			<Label for="b2b-prompt-operator">Default operator ID</Label>
			<Input
				id="b2b-prompt-operator"
				value={getB2bExpressOperatorId(b2bSettings)}
				onchange={(event) =>
					updateB2b(
						setB2bExpressOperatorCredentials(
							b2bSettings,
							event.currentTarget.value,
							getB2bExpressPromptPin(b2bSettings)
						)
					)}
			/>
		</div>
		<div class="space-y-2">
			<Label for="b2b-prompt-pin">Default operator PIN</Label>
			<Input
				id="b2b-prompt-pin"
				value={getB2bExpressPromptPin(b2bSettings)}
				onchange={(event) =>
					updateB2b(
						setB2bExpressOperatorCredentials(
							b2bSettings,
							getB2bExpressOperatorId(b2bSettings),
							event.currentTarget.value
						)
					)}
			/>
		</div>
	{/if}
</div>
