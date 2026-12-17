import { provideInvoke, isApiReady, type Invoke } from '../api';
import { invoke } from '@tauri-apps/api/core';

const platformCommands = new Set(['close_splashscreen', 'reboot', 'mcp_status']);

const actionInvoke: Invoke = <T = unknown>(cmd: string, args?: unknown) => {
	if (platformCommands.has(cmd)) {
		return invoke<T>(cmd, args as Record<string, unknown> | undefined);
	}
	return invoke<T>('action', { action: cmd, params: args ?? {} });
};

provideInvoke(actionInvoke);
isApiReady.set(true);
