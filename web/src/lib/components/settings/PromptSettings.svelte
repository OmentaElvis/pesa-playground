<script lang="ts">
	import { settings } from '$lib/stores/settings';
	import * as Card from '$lib/components/ui/card';
	import {
		defaultB2bExpressPromptSettings,
		defaultStkPromptSettings
	} from '$lib/prompts';
	import type { B2bExpressPromptSettings, StkPromptSettings } from '$lib/api';
	import PromptSettingsEditor from './PromptSettingsEditor.svelte';

	async function updateStkPrompt(
		event: CustomEvent<StkPromptSettings | B2bExpressPromptSettings>
	) {
		await settings.set({ stk_prompt: event.detail as StkPromptSettings });
	}

	async function updateB2bExpressPrompt(
		event: CustomEvent<StkPromptSettings | B2bExpressPromptSettings>
	) {
		await settings.set({ b2b_express_prompt: event.detail as B2bExpressPromptSettings });
	}
</script>

<div class="space-y-6">
	<Card.Root>
		<Card.Header>
			<Card.Title>STK Push Prompts</Card.Title>
			<Card.Description>
				Control whether STK push prompts wait for a manual response or resolve automatically.
				Project prompt overrides take precedence over these defaults.
			</Card.Description>
		</Card.Header>
		<Card.Content>
			<PromptSettingsEditor
				kind="stk"
				settings={$settings.stk_prompt ?? defaultStkPromptSettings()}
				on:change={updateStkPrompt}
			/>
		</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title>B2B Express Checkout Prompts</Card.Title>
			<Card.Description>
				Control whether B2B Express Checkout merchant prompts wait for a manual response or
				resolve automatically. Project prompt overrides take precedence over these defaults.
			</Card.Description>
		</Card.Header>
		<Card.Content>
			<PromptSettingsEditor
				kind="b2b"
				settings={$settings.b2b_express_prompt ?? defaultB2bExpressPromptSettings()}
				on:change={updateB2bExpressPrompt}
			/>
		</Card.Content>
	</Card.Root>
</div>
