<script lang="ts">
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import { Button } from '$lib/components/ui/button';
	import { Maximize2, Minus, X } from 'lucide-svelte';

	const appWindow = getCurrentWindow();
	let { titlebar }: { titlebar: HTMLDivElement | null } = $props();

	$effect(() => {
		const element = titlebar;
		if (!element) return;

		const handleMouseDown = (event: MouseEvent) => {
			if (event.buttons !== 1) return;
			if (event.detail === 2) {
				appWindow.toggleMaximize();
			} else {
				appWindow.startDragging();
			}
		};

		element.addEventListener('mousedown', handleMouseDown);
		return () => element.removeEventListener('mousedown', handleMouseDown);
	});
</script>

<Button onclick={() => appWindow.minimize()} variant="ghost" class="rounded-none">
	<Minus />
</Button>
<Button onclick={() => appWindow.toggleMaximize()} variant="ghost" class="rounded-none">
	<Maximize2 />
</Button>
<Button onclick={() => appWindow.close()} variant="ghost" class="rounded-none hover:bg-red-500">
	<X />
</Button>
