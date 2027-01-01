import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const workspaceRoot = fileURLToPath(new URL('../..', import.meta.url));

const child = spawn(
	'cargo',
	['run', '-q', '-p', 'pesa-actions', '--bin', 'export_contract', '--', '.'],
	{
		cwd: workspaceRoot,
		stdio: 'inherit'
	}
);

child.on('error', (error) => {
	console.error(`Failed to run contract exporter: ${error.message}`);
	process.exit(1);
});

child.on('exit', (code, signal) => {
	if (signal) {
		console.error(`Contract exporter terminated by signal ${signal}`);
		process.exit(1);
	}
	process.exit(code ?? 1);
});
