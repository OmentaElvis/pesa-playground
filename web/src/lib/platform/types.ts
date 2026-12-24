export type SystemTheme = 'light' | 'dark';

export interface McpStatus {
	enabled: boolean;
	url: string | null;
	profile: string;
	read_only: boolean;
}
