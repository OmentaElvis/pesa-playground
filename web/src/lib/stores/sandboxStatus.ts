import {
	getProject,
	listRunningSandboxes,
	listen,
	type SandboxStatusPayload,
	type Status
} from '$lib/api';
import { get, writable } from 'svelte/store';
import { toast } from 'svelte-sonner';

export type SandboxStatus = 'off' | 'starting' | 'on' | 'error';

export interface SandboxInfo extends SandboxStatusPayload {
	name: string;
	status: SandboxStatus;
}

export const sandboxes = writable<Map<number, SandboxInfo>>(new Map());

const projectNames = new Map<number, string>();
let hydrated = false;
let initialized = false;

function rememberProjectNames(projects: Array<{ id: number; name: string }>) {
	for (const project of projects) {
		projectNames.set(project.id, project.name);
	}
}

function resolveSandboxName(projectId: number): string {
	const existing = get(sandboxes).get(projectId)?.name;
	return existing ?? projectNames.get(projectId) ?? `Project ${projectId}`;
}

function updateSandboxName(projectId: number, name: string) {
	projectNames.set(projectId, name);
	sandboxes.update((map) => {
		const current = map.get(projectId);
		if (!current || current.name === name) return map;
		const next = new Map(map);
		next.set(projectId, { ...current, name });
		return next;
	});
}

export function applySandboxStatus(payload: SandboxStatusPayload) {
	const projectId = payload.project_id;
	const knownName = get(sandboxes).get(projectId)?.name ?? projectNames.get(projectId);
	const name = resolveSandboxName(projectId);

	sandboxes.update((map) => {
		const next = new Map(map);
		if (payload.status === 'off') {
			next.delete(projectId);
		} else {
			next.set(projectId, {
				name,
				project_id: projectId,
				host: payload.host,
				port: payload.port,
				status: payload.status as SandboxStatus,
				error: payload.error ?? undefined
			});
		}
		return next;
	});

	if (!knownName && payload.status !== 'off') {
		void getProject(projectId)
			.then((project) => updateSandboxName(projectId, project.name))
			.catch(() => {});
	}
}

export async function getSandboxes() {
	try {
		const list = await listRunningSandboxes();
		const projects = await Promise.all(
			list.map((info) => getProject(info.project_id).catch(() => null))
		);
		projects.forEach((project, index) => {
			if (project) {
				projectNames.set(list[index].project_id, project.name);
			}
		});

		const map = new Map<number, SandboxInfo>();
		for (const info of list) {
			map.set(info.project_id, {
				name: resolveSandboxName(info.project_id),
				project_id: info.project_id,
				host: '127.0.0.1',
				port: info.port,
				status: info.status as SandboxStatus,
				error: info.error ?? undefined
			});
		}

		sandboxes.set(map);
		hydrated = true;
	} catch (err) {
		console.log(err);
	}
}

export function hydrateSandboxes(list: Status[], projects: Array<{ id: number; name: string }>) {
	rememberProjectNames(projects);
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

	listen('sandbox_status', ({ payload }: { payload: SandboxStatusPayload }) => {
		const name = resolveSandboxName(payload.project_id);
		if (payload.status === 'on') {
			toast.success(`Sandbox for "${name}" started on port ${payload.port}.`);
		} else if (payload.status === 'error') {
			toast.error(`Sandbox for "${name}" failed: ${payload.error}`);
		} else if (payload.status === 'off') {
			toast.info(`Sandbox for "${name}" stopped.`);
		}
	});

	if (!hydrated) {
		void getSandboxes();
	}
	initialized = true;
}
