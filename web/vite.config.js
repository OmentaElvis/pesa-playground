import { defineConfig } from 'vite';
import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import path from 'path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const host = process.env.TAURI_DEV_HOST;
const webRoot = fileURLToPath(new URL('.', import.meta.url));
const workspaceRoot = fileURLToPath(new URL('..', import.meta.url));
const contractSourceDirs = [
	path.join(workspaceRoot, 'crates/pesa-actions/src'),
	path.join(workspaceRoot, 'crates/pesa-macros/src'),
	path.join(workspaceRoot, 'crates/pesa-core/src')
];

/** @returns {import('vite').Plugin} */
function contractWatcher() {
	/** @type {ReturnType<typeof setTimeout> | undefined} */
	let timer;
	let running = false;
	let pending = false;

	const regenerate = () => {
		if (running) {
			pending = true;
			return;
		}
		running = true;
		const child = spawn(process.execPath, [path.join(webRoot, 'scripts/export-contract.mjs')], {
			cwd: webRoot,
			stdio: 'inherit'
		});
		const finish = () => {
			running = false;
			if (pending) {
				pending = false;
				regenerate();
			}
		};
		child.on('error', (error) => {
			console.error(`[contract] failed to start exporter: ${error.message}`);
			finish();
		});
		child.on('exit', (code) => {
			if (code && code !== 0) {
				console.error(`[contract] export failed with exit code ${code}`);
			}
			finish();
		});
	};

	/** @param {string} file */
	const isContractSource = (file) =>
		file.endsWith('.rs') &&
		contractSourceDirs.some((dir) => file === dir || file.startsWith(`${dir}${path.sep}`));

	return {
		name: 'pesa-contract-watcher',
		apply: 'serve',
		/** @param {import('vite').ViteDevServer} server */
		configureServer(server) {
			server.watcher.add(contractSourceDirs);
			/** @param {string} file */
			const schedule = (file) => {
				if (!isContractSource(path.resolve(file))) return;
				clearTimeout(timer);
				timer = setTimeout(regenerate, 300);
			};
			server.watcher.on('change', schedule);
			server.watcher.on('add', schedule);
		}
	};
}

// https://vite.dev/config/
export default defineConfig(({ mode }) => {
	const target = mode === 'tauri' ? 'tauri' : 'web';

	return {
		plugins: [contractWatcher(), sveltekit(), tailwindcss()],
		resolve: {
			alias: {
				'$runtime/api-provider': path.resolve(`src/lib/${target}/api-provider.ts`),
				'$runtime/event': path.resolve(`src/lib/${target}/event.ts`),
				'$runtime/platform': path.resolve(`src/lib/${target}/platform.ts`)
			}
		},
		// Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
		//
		// 1. prevent Vite from obscuring rust errors
		clearScreen: false,
		// 2. tauri expects a fixed port, fail if that port is not available
		server: {
			port: target === 'tauri' ? 1420 : 5173,
			strictPort: true,
			host: host || false,
			hmr: host
				? {
						protocol: 'ws',
						host,
						port: 1421
					}
				: undefined,
			watch: {},

			proxy:
				target === 'web'
					? {
							'/rpc': {
								target: 'http://127.0.0.1:3000',
								changeOrigin: true
							},
							'/snapshot': {
								target: 'http://127.0.0.1:3000',
								changeOrigin: true
							},
							'/ws': {
								target: 'http://127.0.0.1:3000',
								ws: true
							}
						}
					: undefined
		}
	};
});
