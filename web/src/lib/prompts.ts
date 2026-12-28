import type {
	AutoB2bExpressResponse,
	AutoStkResponse,
	B2bExpressPromptSettings,
	StkPromptSettings
} from '$lib/api';

export const DEFAULT_PROMPT_TIMEOUT_SECS = 30;

export function defaultStkPromptSettings(): StkPromptSettings {
	return {
		timeout_secs: DEFAULT_PROMPT_TIMEOUT_SECS,
		auto_response: null,
		auto_response_delay_secs: 0
	};
}

export function defaultB2bExpressPromptSettings(): B2bExpressPromptSettings {
	return {
		timeout_secs: DEFAULT_PROMPT_TIMEOUT_SECS,
		auto_response: null,
		auto_response_delay_secs: 0
	};
}

export type StkPromptMode =
	| 'manual'
	| 'accepted'
	| 'cancelled'
	| 'offline'
	| 'timeout'
	| 'failed';

export const stkPromptModes: Array<{ value: StkPromptMode; label: string }> = [
	{ value: 'manual', label: 'Manual prompt' },
	{ value: 'accepted', label: 'Auto accept' },
	{ value: 'cancelled', label: 'Auto cancel' },
	{ value: 'offline', label: 'Auto offline' },
	{ value: 'timeout', label: 'Auto timeout' },
	{ value: 'failed', label: 'Auto failure' }
];

export function getStkPromptMode(settings?: StkPromptSettings | null): StkPromptMode {
	const response = settings?.auto_response;
	if (!response) {
		return 'manual';
	}
	if (typeof response === 'string') {
		return response;
	}
	if ('accepted' in response) {
		return 'accepted';
	}
	return 'failed';
}

export function getStkPromptPin(settings?: StkPromptSettings | null): string {
	const response = settings?.auto_response;
	if (response && typeof response === 'object' && 'accepted' in response) {
		return response.accepted.pin;
	}
	return '1234';
}

export function getStkPromptFailureMessage(settings?: StkPromptSettings | null): string {
	const response = settings?.auto_response;
	if (response && typeof response === 'object' && 'failed' in response) {
		return response.failed;
	}
	return 'Payment failed';
}

export function setStkPromptMode(
	settings: StkPromptSettings | null | undefined,
	mode: StkPromptMode
): StkPromptSettings {
	const current = settings ?? defaultStkPromptSettings();
	let auto_response: AutoStkResponse | null;
	switch (mode) {
		case 'manual':
			auto_response = null;
			break;
		case 'accepted':
			auto_response = { accepted: { pin: getStkPromptPin(current) } };
			break;
		case 'failed':
			auto_response = { failed: getStkPromptFailureMessage(current) };
			break;
		default:
			auto_response = mode;
	}
	return {
		...defaultStkPromptSettings(),
		...current,
		auto_response
	};
}

export function setStkPromptPin(
	settings: StkPromptSettings | null | undefined,
	pin: string
): StkPromptSettings {
	const current = settings ?? defaultStkPromptSettings();
	return {
		...defaultStkPromptSettings(),
		...current,
		auto_response: { accepted: { pin } }
	};
}

export function setStkPromptFailureMessage(
	settings: StkPromptSettings | null | undefined,
	message: string
): StkPromptSettings {
	const current = settings ?? defaultStkPromptSettings();
	return {
		...defaultStkPromptSettings(),
		...current,
		auto_response: { failed: message }
	};
}

export type B2bExpressPromptMode =
	| 'manual'
	| 'accepted'
	| 'cancelled'
	| 'timeout'
	| 'missing_nominated_number'
	| 'merchant_kyc_fail'
	| 'network_error'
	| 'ussd_exception';

export const b2bExpressPromptModes: Array<{ value: B2bExpressPromptMode; label: string }> = [
	{ value: 'manual', label: 'Manual prompt' },
	{ value: 'accepted', label: 'Auto accept' },
	{ value: 'cancelled', label: 'Auto cancel (4001)' },
	{ value: 'timeout', label: 'Auto timeout' },
	{ value: 'missing_nominated_number', label: 'Missing nominated number (4104)' },
	{ value: 'merchant_kyc_fail', label: 'Merchant KYC fail (4102)' },
	{ value: 'network_error', label: 'USSD network error (4201)' },
	{ value: 'ussd_exception', label: 'USSD exception error (4203)' }
];

export function getB2bExpressPromptMode(
	settings?: B2bExpressPromptSettings | null
): B2bExpressPromptMode {
	const response = settings?.auto_response;
	if (!response) {
		return 'manual';
	}
	if (typeof response === 'string') {
		return response;
	}
	return 'accepted';
}

export function getB2bExpressOperatorId(settings?: B2bExpressPromptSettings | null): string {
	const response = settings?.auto_response;
	if (response && typeof response === 'object' && 'accepted' in response) {
		return response.accepted.operator_id;
	}
	return 'admin';
}

export function getB2bExpressPromptPin(settings?: B2bExpressPromptSettings | null): string {
	const response = settings?.auto_response;
	if (response && typeof response === 'object' && 'accepted' in response) {
		return response.accepted.pin;
	}
	return 'admin';
}

export function setB2bExpressPromptMode(
	settings: B2bExpressPromptSettings | null | undefined,
	mode: B2bExpressPromptMode
): B2bExpressPromptSettings {
	const current = settings ?? defaultB2bExpressPromptSettings();
	let auto_response: AutoB2bExpressResponse | null;
	if (mode === 'manual') {
		auto_response = null;
	} else if (mode === 'accepted') {
		auto_response = {
			accepted: {
				operator_id: getB2bExpressOperatorId(current),
				pin: getB2bExpressPromptPin(current)
			}
		};
	} else {
		auto_response = mode;
	}
	return {
		...defaultB2bExpressPromptSettings(),
		...current,
		auto_response
	};
}

export function setB2bExpressOperatorCredentials(
	settings: B2bExpressPromptSettings | null | undefined,
	operatorId: string,
	pin: string
): B2bExpressPromptSettings {
	const current = settings ?? defaultB2bExpressPromptSettings();
	return {
		...defaultB2bExpressPromptSettings(),
		...current,
		auto_response: {
			accepted: {
				operator_id: operatorId,
				pin
			}
		}
	};
}
