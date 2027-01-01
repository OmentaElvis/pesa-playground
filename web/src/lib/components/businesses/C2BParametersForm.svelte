<script lang="ts">
	import * as Select from '$lib/components/ui/select';
	import { Input } from '$lib/components/ui/input';
	import { Label } from '$lib/components/ui/label';
	import { ResponseType } from '$lib/api';

	let {
		response_type = $bindable(),
		validation_url = $bindable(),
		confirmation_url = $bindable()
	} = $props<{
		response_type: ResponseType | null | undefined;
		validation_url: string | null | undefined;
		confirmation_url: string | null | undefined;
	}>();
</script>

<span class="mt-4 text-lg font-bold">C2B parameters</span>
<span class="text-sm">
	These can be modified using c2b <pre>/mpesa/c2b/v1/registerurl</pre>
</span>
<div class="grid grid-cols-4 items-center gap-4">
	<Label for="responseType" class="text-right">Response Type</Label>
	<Select.Root type="single" bind:value={response_type}>
		<Select.Trigger class="col-span-3">
			{response_type || 'Select a response type'}
		</Select.Trigger>
		<Select.Content>
			<Select.Item value={ResponseType.Completed}>Completed</Select.Item>
			<Select.Item value={ResponseType.Cancelled}>Cancelled</Select.Item>
		</Select.Content>
	</Select.Root>
</div>
<div class="grid grid-cols-4 items-center gap-4">
	<Label for="validationUrl" class="text-right">Validation URL</Label>
	<Input id="validationUrl" type="text" class="col-span-3" bind:value={validation_url} />
</div>
<div class="grid grid-cols-4 items-center gap-4">
	<Label for="confirmationUrl" class="text-right">Confirmation URL</Label>
	<Input id="confirmationUrl" type="text" class="col-span-3" bind:value={confirmation_url} />
</div>
