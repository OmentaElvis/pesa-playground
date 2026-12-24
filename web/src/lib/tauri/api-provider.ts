import { provideInvoke, type Invoke } from '../api';
import { invoke } from '@tauri-apps/api/core';

const actionInvoke: Invoke = <T = unknown>(cmd: string, args?: unknown) => {
	return invoke<T>('action', { action: cmd, params: args ?? {} });
};

provideInvoke(actionInvoke);
