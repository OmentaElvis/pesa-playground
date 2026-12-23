import { getProject, listRunningSandboxes, listen } from '$lib/api';
import { writable } from 'svelte/store';
import { toast } from 'svelte-sonner';

export type SandboxStatus = 'off' | 'starting' | 'on' | 'error';

interface SandboxStatusPayload {
	project_id: number;
	host: string;
	port: number;
	status: SandboxStatus;
	error?: string;
}

export interface SandboxInfo extends SandboxStatusPayload {
	name: string;
}

export async function getSandboxes() {
	try {
		let list = await listRunningSandboxes();
		let map = new Map<number, SandboxInfo>();

		for (let info of list) {
			let project = await getProject(info.project_id);

			map.set(info.project_id, {
				name: project.name,
				project_id: info.project_id,
				host: '127.0.0.1',
				port: info.port,
				status: info.status as SandboxStatus,
				error: info.error ?? undefined
			});
		}

		sandboxes.update(() => map);
	} catch (err) {
		console.log(err);
	}
}

export const sandboxes = writable<Map<number, SandboxInfo>>(new Map());

let hydrated = false;
let initialized = false;

export function hydrateSandboxes(
	list: Array<{
		project_id: number;
		port: number;
		error?: string | null;
		status: string;
	}>,
	projects: Array<{ id: number; name: string }>
) {
	const projectNames = new Map(projects.map((project) => [project.id, project.name]));
	const map = new Map<number, SandboxInfo>();
	for (const info of list) {
		map.set(info.project_id, {
			name: projectNames.get(info.project_id) ?? `Project ${info.project_id}`,
			project_id: info.project_id,
			host: '127.0.0.1',
			port: info.port,
			status: info.status as SandboxStatus,
			error: info.error ?? undefined
		});
	}
	sandboxes.set(map);
	hydrated = true;
}

export function initSandboxStatus() {
	if (initialized) {
		return;
	}

	listen('sandbox_status', async ({ payload }: { payload: SandboxStatusPayload }) => {
		let project = await getProject(payload.project_id);
		let info: SandboxInfo = {
			name: project.name,
			port: payload.port,
			project_id: payload.project_id,
			status: payload.status,
			error: payload.error,
			host: payload.host
		};

		if (payload.status === 'on') {
			toast.success(`Sandbox for "${info.name}" started on port ${payload.port}.`);
		} else if (payload.status === 'error') {
			toast.error(`Sandbox for "${info.name}" failed: ${payload.error}`);
		} else if (payload.status === 'off') {
			toast.info(`Sandbox for "${info.name}" stopped.`);
		}

		sandboxes.update((m) => {
			if (payload.status === 'off') {
				m.delete(info.project_id);
			} else {
				m.set(info.project_id, info);
			}

			return m;
		});
	});

	if (!hydrated) {
		getSandboxes();
	}
	initialized = true;
}
