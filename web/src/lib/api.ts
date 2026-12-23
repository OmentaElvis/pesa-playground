import { writable } from 'svelte/store';
import { formatAmount } from './utils';
import {
	AccountType,
	TransactionType,
	getAccount,
	getMmfAccount,
	getUtilityAccount,
	getUser,
	invoke,
	type BusinessSummary,
	type Business,
	type CreateBusiness,
	type UpdateBusiness,
	type CreatePaybillAccount,
	type UpdatePaybillAccount,
	type CreateTillAccount,
	type UpdateTillAccount,
	type CreateProject,
	type UpdateProject,
	type TillAccount,
	type ResponseType,
	type TestPlanPayload,
	type TestStepUpdatePayload,
	type TestProgressLogPayload,
	type TestFinishPayload,
	type TestStartPayload,
	type EventName,
	type TransactionHistoryEntry
} from './generated/contract';

export * from './generated/contract';

export const isApiReady = writable(false);

export type UnlistenFn = () => Promise<void> | void;
export type ListenerFn<T = any> = (event: {
	event: string;
	payload: T;
	version?: number;
	seq?: number;
	emitted_at?: string;
}) => void;
export type Listen = <T = any>(event: string, handler: ListenerFn<T>) => Promise<UnlistenFn>;

const defaultListen: Listen = async (event) => {
	throw new Error(`'listen' function has not been provided. Called with: ${event}`);
};

let listenImpl: Listen = defaultListen;

export const provideListen = (implementation: Listen) => {
	listenImpl = implementation;
};

export const listen: Listen = (...args) => listenImpl(...args);

// Compatibility aliases for the pre-contract type names used by the UI.
export type BusinessData = CreateBusiness;
export type UpdateBusinessData = UpdateBusiness;
export type BusinessDetails = BusinessSummary;
export type BusinessListItem = Business;
export type CreatePaybillAccountData = CreatePaybillAccount;
export type UpdatePaybillAccountData = UpdatePaybillAccount;
export type CreateTillAccountData = CreateTillAccount;
export type UpdateTillAccountData = UpdateTillAccount;
export type TillAccountDetails = TillAccount;
export type ProjectData = CreateProject;
export type UpdateProjectData = UpdateProject;
export const C2BResponseType = {
	Canceled: 'Cancelled',
	Completed: 'Completed'
} as const;
export type C2BResponseType = ResponseType;
export type TestStartEvent = TestStartPayload;
export type TestPlanEvent = TestPlanPayload;
export type TestStepUpdateEvent = TestStepUpdatePayload;
export type TestProgressLogEvent = TestProgressLogPayload;
export type TestFinishEvent = TestFinishPayload;

export function formatTransactionAmount(amount: number): string {
	return formatAmount(amount / 100);
}

export function formatTransactionDate(dateString: string): string {
	const date = new Date(dateString);
	return date.toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric' });
}

export async function resolveAccountAndNavigate(
	id: number | null,
	goto: (
		href: string,
		opts?: {
			replaceState?: boolean | undefined;
			noScroll?: boolean | undefined;
			keepfocus?: boolean | undefined;
			state?: any;
		}
	) => Promise<void>
) {
	if (!id) return;

	const account = await getAccount(id);
	if (!account) return;

	switch (account.account_type) {
		case AccountType.Mmf: {
			const mmf = await getMmfAccount(account.id);
			if (!mmf) return;
			await goto(`/businesses/${mmf.business_id}`);
			break;
		}
		case AccountType.System:
			await goto('/account/system');
			break;
		case AccountType.Utility: {
			const utility = await getUtilityAccount(account.id);
			if (!utility) return;
			await goto(`/businesses/${utility.business_id}`);
			break;
		}
		case AccountType.User: {
			const user = await getUser(account.id);
			if (!user) return;
			await goto(`/users/${user.account_id}`);
			break;
		}
	}
}

export async function closeSplashscreen(): Promise<void> {
	return invoke<void>('close_splashscreen');
}

export type CalculatedDirection = 'Inflow' | 'Outflow' | 'Internal' | 'None';

export function getTransactionDirection(
	transaction: TransactionHistoryEntry,
	perspective: number | number[] | null | undefined
): CalculatedDirection {
	if (transaction.transaction_type === TransactionType.RevenueSweep) {
		return 'Internal';
	}

	if (perspective == null) {
		return 'None';
	}

	if (
		(typeof perspective === 'number' && perspective > 0) ||
		(Array.isArray(perspective) && perspective.length > 0)
	) {
		const isReceiver = Array.isArray(perspective)
			? perspective.includes(transaction.receiver_id)
			: transaction.receiver_id === perspective;
		const isSender = Array.isArray(perspective)
			? perspective.includes(transaction.sender_id ?? -1)
			: transaction.sender_id === perspective;

		if (isReceiver) {
			return 'Inflow';
		}
		if (isSender) {
			return 'Outflow';
		}
		return 'None';
	}

	if (perspective === 0) {
		if (transaction.sender_id == null || transaction.sender_id === 0) {
			return 'Outflow';
		}
		if (transaction.receiver_id === 0) {
			return 'Inflow';
		}
		return 'None';
	}

	return 'None';
}

export const TestEvents = {
	Start: 'self_test_start',
	Plan: 'self_test_plan',
	StepUpdate: 'self_test_step_update',
	Finish: 'self_test_finish',
	ProgressLog: 'self_test_progress_log'
} as const satisfies Record<string, EventName>;
