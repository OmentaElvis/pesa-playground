<script lang="ts">
	export let requestedAt: string | null | undefined = null;
	export let timeoutSecs = 30;
	export let now = Date.now();

	let totalMs = 30000;
	let startMs = Number.NaN;
	let remainingMs = 30000;
	let remainingSecs = 30;
	let percentElapsed = 0;
	let expired = false;
	let urgent = false;
	let label = '';

	$: totalMs = Math.max(1, timeoutSecs) * 1000;
	$: startMs = requestedAt ? Date.parse(requestedAt) : Number.NaN;
	$: remainingMs = Number.isFinite(startMs)
		? Math.min(totalMs, Math.max(0, startMs + totalMs - now))
		: totalMs;
	$: remainingSecs = Math.ceil(remainingMs / 1000);
	$: percentElapsed = Math.min(100, Math.max(0, 100 - (remainingMs / totalMs) * 100));
	$: expired = remainingMs <= 0;
	$: urgent = !expired && remainingSecs <= 5;
	$: label = expired ? 'Timed out' : `Expires in ${remainingSecs}s`;
</script>

<div class="space-y-1.5">
	<div class="flex items-center justify-between gap-3 text-xs">
		<span class="font-medium text-muted-foreground">Prompt timeout</span>
		<span
			class={expired
				? 'font-medium text-destructive'
				: urgent
					? 'font-medium text-orange-600 dark:text-orange-400'
					: 'font-medium text-muted-foreground'}
		>
			{label}
		</span>
	</div>
	<div
		role="progressbar"
		aria-label="Prompt timeout progress"
		aria-valuemin="0"
		aria-valuemax="100"
		aria-valuenow={Math.round(percentElapsed)}
		aria-valuetext={label}
		class="h-1.5 w-full overflow-hidden rounded-full bg-muted"
	>
		<div
			class={expired
				? 'h-full rounded-full bg-destructive transition-[width] duration-200 ease-linear'
				: urgent
					? 'h-full rounded-full bg-orange-500 transition-[width] duration-200 ease-linear'
					: 'h-full rounded-full bg-primary transition-[width] duration-200 ease-linear'}
			style={`width: ${percentElapsed}%`}
		></div>
	</div>
</div>
