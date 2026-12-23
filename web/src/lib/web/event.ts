import { footerWidgetStore } from '../stores/footerWidgetStore';
import ConnectionStatusWidget from '../components/widgets/ConnectionStatusWidget.svelte';
import {
	startRuntimeSync,
	type RuntimeEventEnvelope,
	type RuntimeSnapshot,
	type RuntimeTransport
} from '$lib/runtime/sync';

console.log('Providing Web (WebSocket) runtime transport');

const webTransport: RuntimeTransport = {
	async snapshot() {
		const response = await fetch('/snapshot');
		if (!response.ok) {
			const body = await response.json().catch(() => null);
			const message = body?.error?.message || `HTTP error! status: ${response.status}`;
			throw new Error(`Failed to load runtime snapshot: ${message}`);
		}
		return (await response.json()) as RuntimeSnapshot;
	},
	async connect(cursor, handlers) {
		const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
		const url = `${protocol}//${window.location.host}/ws?cursor=${cursor}`;
		console.log(`[WebSocket] Connecting from cursor ${cursor}...`);

		const socket = new WebSocket(url);
		let closed = false;

		socket.onopen = () => {
			if (closed) return;
			console.log('[WebSocket] Connection established.');
			handlers.onOpen();
		};

		socket.onmessage = (event) => {
			try {
				const parsed = JSON.parse(event.data) as RuntimeEventEnvelope;
				if (parsed && typeof parsed.event === 'string') {
					handlers.onEvent(parsed);
				}
			} catch (error) {
				console.error('[WebSocket] Failed to parse message:', error);
			}
		};

		socket.onclose = () => {
			if (closed) return;
			closed = true;
			console.log('[WebSocket] Connection closed.');
			handlers.onClose();
		};

		socket.onerror = (error) => {
			console.error('[WebSocket] Error:', error);
		};

		return {
			close() {
				if (closed) return;
				closed = true;
				socket.close();
			}
		};
	}
};

startRuntimeSync(webTransport);

// Register the connection status widget in the footer
footerWidgetStore.register({
	id: 'connection-status',
	component: ConnectionStatusWidget
});
