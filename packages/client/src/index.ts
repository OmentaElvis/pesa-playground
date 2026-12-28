import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";

import {
  createContractActions,
  type ActionArgsMap,
  type ActionName,
  type ActionResultMap,
  type B2bExpressPromptResponse,
  type BusinessOperator as WireBusinessOperator,
  type BusinessSummary as WireBusinessSummary,
  type ContractActions,
  type CreateProject,
  type PaybillAccountDetails as WirePaybillAccountDetails,
  type EventName,
  type EventPayload,
  type Invoke,
  type PendingB2bExpressPrompt,
  type PendingStkPrompt,
  type ProjectDetails,
  type ResponseType,
  type SimulationMode as ContractSimulationMode,
  type StkpushEvent,
  type TillAccount as WireTillAccount,
  type Transaction as WireTransaction,
  type User as WireUser,
  type UserResponse,
} from "./generated/contract.js";

export {
  ACTION_NAMES,
  CONTRACT_VERSION,
  createContractActions,
  EVENT_CONTRACT_VERSION,
  EVENT_NAMES,
} from "./generated/contract.js";
export type {
  ActionArgs,
  ActionArgsMap,
  ActionName,
  ActionResult,
  ActionResultMap,
  ContractActions,
  EventName,
  EventPayload,
  EventPayloadMap,
} from "./generated/contract.js";

type Json = Record<string, any>;

const FRAME_PREFIX = "@@PPG@@ ";

export type SimulationMode = ContractSimulationMode;

export interface TillOptions {
  number?: number | string;
  responseType?: ResponseType;
  validationUrl?: string | null;
  confirmationUrl?: string | null;
  locationDescription?: string | null;
}

export interface BusinessOptions {
  name?: string;
  shortCode?: string | number;
  workingBalance?: number;
  utilityBalance?: number;
  till?: number | string | boolean | TillOptions;
}

export interface ProjectOptions {
  name?: string;
  callbackUrl?: string | null;
  prefix?: string | null;
  simulationMode?: SimulationMode;
  stkDelay?: number;
  txnDelay?: number;
}

export interface CredentialsOptions {
  consumerKey?: string;
  consumerSecret?: string;
  passkey?: string;
}

export interface UserBootstrapOptions {
  count?: number;
  firstPhone?: string | number;
  balance?: number;
  pin?: string | number;
  explicit?: UserOptions[];
}

export interface SandboxOptions {
  host?: string;
  port?: number;
  autoStart?: boolean;
}

export interface StartPesaOptions {
  sandbox?: SandboxOptions;
  business?: BusinessOptions;
  project?: ProjectOptions;
  credentials?: CredentialsOptions;
  users?: UserBootstrapOptions;
  pesaBin?: string;
  env?: NodeJS.ProcessEnv;
  readyTimeoutMs?: number;
}

export interface TillAccount {
  id: number;
  businessId: number;
  tillNumber: number;
  responseType?: string | null;
  validationUrl?: string | null;
  confirmationUrl?: string | null;
  locationDescription?: string | null;
  createdAt?: string;
}

export interface Business {
  id: number;
  name: string;
  shortCode: string;
  chargesAmount: number;
  workingBalance: number;
  utilityBalance: number;
  till?: TillAccount;
}

export interface PesaCredentials {
  consumerKey: string;
  consumerSecret: string;
  passkey: string;
  shortCode: string;
  tillNumber?: number;
}

export interface UserOptions {
  name?: string;
  phone?: string | number;
  balance?: number;
  pin?: string | number;
}

export interface User {
  id: number;
  name: string;
  phone: string;
  balance: number;
  pin: string;
  disabled: boolean;
  imsi: string;
  createdAt: string;
  registeredAt: string;
  lastSwapDate?: string | null;
}

export interface BootstrapProject {
  id: number;
  name: string;
  businessId: number;
  callbackUrl?: string | null;
  prefix?: string | null;
  simulationMode: string;
  stkDelay: number;
  txnDelay: number;
}

export interface BootstrapSandbox {
  host: string;
  port: number;
  url: string;
}

export interface BootstrapUser {
  id: number;
  name: string;
  phone: string;
  balance: number;
  pin: string;
}

export interface PesaBootstrap {
  business: Business;
  project: BootstrapProject;
  credentials: PesaCredentials;
  sandbox: BootstrapSandbox | null;
  users: BootstrapUser[];
}

export interface Transaction {
  id: string;
  amount: number;
  fee: number;
  currency: string;
  status: string;
  transactionType: string;
  from?: number | null;
  to: number;
  notes?: unknown;
  reversalOf?: string | null;
  createdAt: string;
  updatedAt?: string | null;
}

export interface TransactionWaitOptions {
  amount?: number;
  phone?: string;
  status?: WireTransaction["status"];
  transactionType?: WireTransaction["transaction_type"];
  from?: number;
  to?: number;
  predicate?: (transaction: Transaction) => boolean;
  timeoutMs?: number;
  pollMs?: number;
}

export interface StkPrompt {
  checkoutId: string;
  projectId: number;
  userPhone: string;
  businessName: string;
  amount: number;
  requestedAt: string;
  accept(pin?: string): Promise<boolean>;
  cancel(): Promise<boolean>;
  timeout(): Promise<boolean>;
  offline(): Promise<boolean>;
  fail(message: string): Promise<boolean>;
}

export type StkDefaultResponse =
  | "accept"
  | "cancel"
  | "timeout"
  | "offline"
  | "fail"
  | { type: "accept"; pin?: string }
  | { type: "cancel" }
  | { type: "timeout" }
  | { type: "offline" }
  | { type: "fail"; message?: string };

export interface StkResource {
  pending(): Promise<StkPrompt[]>;
  accept(checkoutId: string, pin?: string): Promise<boolean>;
  cancel(checkoutId: string): Promise<boolean>;
  timeout(checkoutId: string): Promise<boolean>;
  offline(checkoutId: string): Promise<boolean>;
  fail(checkoutId: string, message: string): Promise<boolean>;
  setDefaultResponse(response: StkDefaultResponse | null): void;
  onPrompt(handler: (prompt: StkPrompt) => void | Promise<void>): () => void;
}

export interface B2bExpressPrompt {
  requestRefId: string;
  projectId: number;
  merchantBusinessId: number;
  merchantBusinessName: string;
  merchantTillNumber: string;
  vendorName: string;
  vendorPaybillNumber: string;
  amount: number;
  paymentReference: string;
  requestedAt: string;
  accept(operatorId?: string, pin?: string): Promise<boolean>;
  cancel(): Promise<boolean>;
  timeout(): Promise<boolean>;
  missingNominatedNumber(): Promise<boolean>;
  merchantKycFail(): Promise<boolean>;
  networkError(): Promise<boolean>;
  ussdException(): Promise<boolean>;
}

export type B2bExpressDefaultResponse =
  | "accept"
  | "cancel"
  | "timeout"
  | "missing_nominated_number"
  | "merchant_kyc_fail"
  | "network_error"
  | "ussd_exception"
  | { type: "accept"; operatorId?: string; pin?: string };

export interface B2bExpressResource {
  pending(): Promise<B2bExpressPrompt[]>;
  accept(requestRefId: string, operatorId?: string, pin?: string): Promise<boolean>;
  cancel(requestRefId: string): Promise<boolean>;
  timeout(requestRefId: string): Promise<boolean>;
  missingNominatedNumber(requestRefId: string): Promise<boolean>;
  merchantKycFail(requestRefId: string): Promise<boolean>;
  networkError(requestRefId: string): Promise<boolean>;
  ussdException(requestRefId: string): Promise<boolean>;
  setDefaultResponse(response: B2bExpressDefaultResponse | null): void;
  onPrompt(handler: (prompt: B2bExpressPrompt) => void | Promise<void>): () => void;
}

export interface UsersResource {
  create(options?: UserOptions): Promise<User>;
  list(): Promise<User[]>;
  get(id: number): Promise<User | null>;
  findByPhone(phone: string): Promise<User | null>;
}

export interface TransactionsResource {
  recent(limit?: number): Promise<Transaction[]>;
  get(id: string): Promise<Transaction | null>;
  waitFor(options?: TransactionWaitOptions): Promise<Transaction>;
}

export interface EventEnvelope<TPayload = unknown> {
  event: string;
  payload: TPayload;
  version: number;
  seq?: number;
  emitted_at?: string;
}

export interface EventsPage {
  cursor: number;
  events: Array<EventEnvelope>;
}

export type EventHandler<TPayload = unknown> = (
  event: EventEnvelope<TPayload>,
) => void | Promise<void>;

export interface EventsResource {
  on<K extends EventName>(event: K, handler: EventHandler<EventPayload<K>>): () => void;
  on(event: "*", handler: EventHandler): () => void;
  since(cursor?: number): Promise<EventsPage>;
}

export interface HealthResponse {
  status: string;
  service: string;
  version: string;
  runtime_kind: string;
  storage: string;
  event_cursor: number;
  events: number;
}

export interface IdleWaitOptions {
  timeoutMs?: number;
  pollMs?: number;
}

export interface IdleStatus {
  idle: boolean;
  pendingActions: number;
  activeJobs: number;
  pendingStkPrompts: number;
  pendingB2bExpressPrompts: number;
  pendingTransactionJobs: number;
}

export interface AccountingSnapshotOptions {
  businessId?: number;
  phones?: string[];
}

export interface BusinessAccounting {
  id: number;
  name: string;
  shortCode: string;
  workingBalance: number;
  utilityBalance: number;
  chargesAmount: number;
  workingAccountId: number;
  utilityAccountId: number;
}

export interface AccountingUser {
  id: number;
  name: string;
  phone: string;
  balance: number;
}

export interface AccountingSnapshot {
  business: BusinessAccounting;
  users: Record<string, AccountingUser>;
}

export interface BusinessAccountingDelta {
  workingBalance?: number;
  utilityBalance?: number;
  chargesAmount?: number;
}

export interface AccountingDeltaInput {
  business?: BusinessAccountingDelta;
  users?: Record<string, number>;
}

export interface AccountingDelta {
  business: {
    workingBalance: number;
    utilityBalance: number;
    chargesAmount: number;
  };
  users: Record<string, number>;
}

export interface AccountingResource {
  snapshot(options?: AccountingSnapshotOptions): Promise<AccountingSnapshot>;
  diff(before: AccountingSnapshot, after: AccountingSnapshot): AccountingDelta;
  expectDeltas(
    before: AccountingSnapshot,
    after: AccountingSnapshot,
    expected: AccountingDeltaInput,
  ): void;
}

export interface B2cOperator {
  id: number;
  businessId: number;
  username: string;
  password: string;
}

export interface B2cSetupOptions {
  businessId?: number;
  username?: string;
  password?: string;
}

export type B2cCommandId = "BusinessPayment" | "SalaryPayment" | "PromotionPayment";

export interface B2cRequestOptions {
  phone: string;
  amount: number;
  resultUrl: string;
  queueTimeoutUrl?: string;
  commandId?: B2cCommandId;
  originatorConversationId?: string;
  remarks?: string;
  occasion?: string;
}

export interface B2cRequestResult {
  status: number;
  ok: boolean;
  body: unknown;
}

export interface B2cSetup {
  businessId: number;
  shortCode: string;
  operator: B2cOperator;
  securityCredential: string;
  request(options: B2cRequestOptions): Promise<B2cRequestResult>;
}

export interface B2cResource {
  setup(options?: B2cSetupOptions): Promise<B2cSetup>;
}

export type B2bCommandId = "BusinessPayBill" | "BusinessBuyGoods" | "BusinessPayToBulk";

export type B2bOperator = B2cOperator;

export interface B2bSetupOptions {
  businessId?: number;
  username?: string;
  password?: string;
}

export interface B2bRequestOptions {
  commandId?: B2bCommandId;
  partyB: string | number;
  amount: number;
  resultUrl: string;
  queueTimeoutUrl?: string;
  accountReference?: string;
  requester?: string;
  remarks?: string;
  occassion?: string;
}

export interface B2bRequestResult {
  status: number;
  ok: boolean;
  body: unknown;
}

export interface B2bSetup {
  businessId: number;
  shortCode: string;
  operator: B2bOperator;
  securityCredential: string;
  request(options: B2bRequestOptions): Promise<B2bRequestResult>;
}

export interface B2bResource {
  setup(options?: B2bSetupOptions): Promise<B2bSetup>;
  kra(): Promise<Business>;
  express: B2bExpressResource;
}

export type C2bAccountType = "paybill" | "till";

export interface C2bSetupOptions {
  businessId?: number;
  accountType?: C2bAccountType;
  accountNumber?: number | string;
  validationUrl?: string | null;
  confirmationUrl?: string | null;
  responseType?: ResponseType;
  locationDescription?: string | null;
}

export interface C2bPayOptions {
  phone: string;
  amount: number;
  accountReference?: string;
}

export interface C2bSetup {
  businessId: number;
  shortCode: string;
  accountType: C2bAccountType;
  accountId: number;
  accountNumber: number;
  pay(options: C2bPayOptions): Promise<void>;
}

export interface C2bRegisterUrlsOptions {
  businessId?: number;
  accountType?: C2bAccountType;
  accountNumber?: number | string;
  validationUrl: string;
  confirmationUrl: string;
  responseType?: ResponseType;
}

export interface C2bRegisterUrlsResult {
  businessId: number;
  shortCode: string;
  accountType: C2bAccountType;
  accountId: number;
  accountNumber: number;
  response: unknown;
}

export interface C2bResource {
  setup(options?: C2bSetupOptions): Promise<C2bSetup>;
  registerUrls(options: C2bRegisterUrlsOptions): Promise<C2bRegisterUrlsResult>;
}

type PesaOverrides = {
  readonly url: string;
  readonly credentials: PesaCredentials;
  readonly business: Business;
  readonly bootstrap: PesaBootstrap;
  readonly accounting: AccountingResource;
  readonly b2b: B2bResource;
  readonly b2c: B2cResource;
  readonly c2b: C2bResource;
  readonly users: UsersResource;
  readonly transactions: TransactionsResource;
  readonly stk: StkResource;
  readonly events: EventsResource;
  createBusiness(options?: BusinessOptions): Promise<Business>;
  createUser(options?: UserOptions): Promise<User>;
  // Lower-level runtime access. Available directly, but not the primary API.
  call<K extends ActionName>(
    action: K,
    params?: ActionArgsMap[K] | null,
  ): Promise<ActionResultMap[K]>;
  health(): Promise<HealthResponse>;
  startSandbox(projectId: number, options?: { host?: string; port?: number }): Promise<string>;
  stopSandbox(projectId: number): Promise<void>;
  createProject(input: CreateProject): Promise<ProjectDetails>;
  idle(): Promise<IdleStatus>;
  waitForIdle(options?: IdleWaitOptions): Promise<IdleStatus>;
  reset(): Promise<void>;
  stop(): Promise<void>;
};

export type Pesa = Omit<
  ContractActions,
  "createBusiness" | "createUser" | "createProject" | "startSandbox" | "stopSandbox"
> &
  PesaOverrides;

export class PesaControlError extends Error {
  readonly kind: string;

  constructor(message: string, kind: string) {
    super(message);
    this.name = "PesaControlError";
    this.kind = kind;
  }
}

interface WireBootstrapTill {
  id: number;
  businessId: number;
  tillNumber: number;
  responseType?: string | null;
  validationUrl?: string | null;
  confirmationUrl?: string | null;
  locationDescription?: string | null;
  createdAt: string;
}

interface WireBootstrapBusiness {
  id: number;
  name: string;
  shortCode: string;
  chargesAmount: number;
  workingBalance: number;
  utilityBalance: number;
  till?: WireBootstrapTill | null;
}

interface WireBootstrapResult {
  business: WireBootstrapBusiness;
  project: BootstrapProject;
  credentials: PesaCredentials;
  sandbox?: BootstrapSandbox | null;
  users: BootstrapUser[];
}

interface ReadyFrame {
  type: "ready";
  protocol: number;
  version?: string;
  bootstrap?: WireBootstrapResult | null;
  [key: string]: unknown;
}

interface ResponseFrame {
  type: "response";
  id: number;
  result?: unknown;
}

interface ErrorFrame {
  type: "error";
  id: number | null;
  error?: {
    kind?: string;
    message?: string;
  };
}

interface EventFrame extends EventEnvelope {
  type: "event";
}

interface WireIdleStatus {
  idle: boolean;
  active_jobs: number;
  pending_stk_prompts: number;
  pending_b2b_express_prompts: number;
  pending_transaction_jobs: number;
}

interface RuntimeProtocol {
  request<T = unknown>(method: string, fields?: Record<string, unknown>): Promise<T>;
  onEvent(handler: (event: EventEnvelope) => void): () => void;
  stop(): Promise<void>;
}

function protocolError(frame: ErrorFrame): PesaControlError {
  return new PesaControlError(
    frame.error?.message ?? "Pesa Playground test runtime request failed",
    frame.error?.kind ?? "runtime",
  );
}

function connectRuntime(
  bin: string,
  env: NodeJS.ProcessEnv,
  readyTimeoutMs: number,
): Promise<{ runtime: RuntimeProtocol; ready: ReadyFrame }> {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, [], {
      env,
      stdio: ["pipe", "pipe", "pipe"],
    });
    const pending = new Map<
      number,
      { resolve: (value: unknown) => void; reject: (error: Error) => void }
    >();
    const stderrChunks: string[] = [];
    const lines = createInterface({ input: child.stdout });
    let nextId = 1;
    let ready = false;
    let closed = false;
    let eventHandler: ((event: EventEnvelope) => void) | undefined;

    const stderrText = () => stderrChunks.join("").trim();
    const failPending = (error: Error) => {
      for (const entry of pending.values()) {
        entry.reject(error);
      }
      pending.clear();
    };

    const readyPromise = new Promise<ReadyFrame>((resolveReady, rejectReady) => {
      const timer = setTimeout(() => {
        rejectReady(
          new Error(
            `Timed out waiting for Pesa Playground test runtime readiness after ${readyTimeoutMs}ms${stderrText() ? `: ${stderrText()}` : ""}`,
          ),
        );
      }, readyTimeoutMs);

      const onStderr = (chunk: Buffer | string) => {
        stderrChunks.push(String(chunk));
        if (stderrChunks.length > 64) {
          stderrChunks.shift();
        }
      };

      const onError = (error: Error) => {
        clearTimeout(timer);
        closed = true;
        if (!ready) {
          rejectReady(
            new Error(
              error.message.includes("ENOENT")
                ? `Could not find the Pesa Playground test runtime '${bin}'. Set PESA_BIN or install the matching platform package.`
                : `Failed to start Pesa Playground test runtime: ${error.message}`,
            ),
          );
        } else {
          failPending(new PesaControlError(error.message, "transport"));
        }
      };

      const onExit = (code: number | null, signal: NodeJS.Signals | null) => {
        clearTimeout(timer);
        closed = true;
        const message = `Pesa Playground test runtime exited (code=${code ?? "null"}, signal=${signal ?? "null"})${stderrText() ? `: ${stderrText()}` : ""}`;
        if (!ready) {
          rejectReady(new Error(message));
        } else {
          failPending(new PesaControlError(message, "transport"));
        }
      };

      child.stderr.on("data", onStderr);
      child.once("error", onError);
      child.once("exit", onExit);

      lines.on("line", (line) => {
        if (!line.startsWith(FRAME_PREFIX)) {
          return;
        }
        let frame: Json;
        try {
          frame = JSON.parse(line.slice(FRAME_PREFIX.length));
        } catch {
          return;
        }

        if (frame.type === "ready") {
          if (ready) {
            return;
          }
          ready = true;
          clearTimeout(timer);
          resolveReady(frame as ReadyFrame);
          return;
        }

        if (frame.type === "response") {
          const response = frame as ResponseFrame;
          const entry = pending.get(response.id);
          if (entry) {
            pending.delete(response.id);
            entry.resolve(response.result);
          }
          return;
        }

        if (frame.type === "error") {
          const errorFrame = frame as ErrorFrame;
          const error = protocolError(errorFrame);
          if (errorFrame.id === null || errorFrame.id === undefined) {
            return;
          }
          const entry = pending.get(errorFrame.id);
          if (entry) {
            pending.delete(errorFrame.id);
            entry.reject(error);
          }
          return;
        }

        if (frame.type === "event") {
          const eventFrame = frame as EventFrame;
          const envelope: EventEnvelope = {
            event: eventFrame.event,
            payload: eventFrame.payload,
            version: eventFrame.version,
            ...(eventFrame.seq !== undefined ? { seq: eventFrame.seq } : {}),
            ...(eventFrame.emitted_at !== undefined
              ? { emitted_at: eventFrame.emitted_at }
              : {}),
          };
          eventHandler?.(envelope);
        }
      });
    });

    readyPromise
      .then((readyFrame) => {
        if (readyFrame.protocol !== 1) {
          throw new Error(
            `Unsupported Pesa Playground test runtime protocol ${readyFrame.protocol}`,
          );
        }
        if (closed) {
          throw new Error("Pesa Playground test runtime closed during startup");
        }

        const protocol: RuntimeProtocol = {
          request<T = unknown>(
            method: string,
            fields: Record<string, unknown> = {},
          ): Promise<T> {
            if (closed) {
              return Promise.reject(
                new PesaControlError("Pesa Playground test runtime is closed", "transport"),
              );
            }
            const id = nextId;
            nextId += 1;
            return new Promise<T>((resolveRequest, rejectRequest) => {
              pending.set(id, {
                resolve: resolveRequest as (value: unknown) => void,
                reject: rejectRequest,
              });
              const line = `${JSON.stringify({ id, method, ...fields })}\n`;
              child.stdin.write(line, (error) => {
                if (error) {
                  pending.delete(id);
                  rejectRequest(
                    new PesaControlError(
                      `Failed to write to Pesa Playground test runtime: ${error.message}`,
                      "transport",
                    ),
                  );
                }
              });
            });
          },
          onEvent(handler) {
            eventHandler = handler;
            return () => {
              if (eventHandler === handler) {
                eventHandler = undefined;
              }
            };
          },
          async stop() {
            if (closed) {
              return;
            }
            const exitPromise = new Promise<void>((resolveExit) => {
              child.once("exit", () => resolveExit());
            });
            try {
              await new Promise<void>((resolveRequest, rejectRequest) => {
                if (closed) {
                  resolveRequest();
                  return;
                }
                const id = nextId;
                nextId += 1;
                pending.set(id, {
                  resolve: () => resolveRequest(),
                  reject: rejectRequest,
                });
                child.stdin.write(`${JSON.stringify({ id, method: "shutdown" })}\n`, (error) => {
                  if (error) {
                    pending.delete(id);
                    rejectRequest(error);
                  }
                });
              });
            } catch {
              // The runtime may already be stopping or closed.
            }
            child.stdin.end();
            const timeout = new Promise<void>((resolveTimeout) => {
              setTimeout(() => {
                if (!closed) {
                  child.kill("SIGKILL");
                }
                resolveTimeout();
              }, 5_000);
            });
            await Promise.race([exitPromise, timeout]);
            await exitPromise;
            closed = true;
          },
        };
        resolve({ runtime: protocol, ready: readyFrame });
      })
      .catch((error: Error) => {
        child.kill("SIGKILL");
        reject(error);
      });
  });
}

function toNumeric(value: number | string, label: string): number {
  const parsed = typeof value === "number" ? value : Number(value);
  if (!Number.isInteger(parsed) || parsed < 0) {
    throw new Error(`${label} must be a non-negative integer`);
  }
  return parsed;
}

function mapTill(raw: WireTillAccount): TillAccount {
  return {
    id: raw.id,
    businessId: raw.business_id,
    tillNumber: raw.till_number,
    responseType: raw.response_type ?? null,
    validationUrl: raw.validation_url ?? null,
    confirmationUrl: raw.confirmation_url ?? null,
    locationDescription: raw.location_description ?? null,
    createdAt: raw.created_at,
  };
}

function mapUser(raw: WireUser): User {
  return {
    id: raw.account_id,
    name: raw.name,
    phone: raw.phone,
    balance: raw.balance / 100,
    pin: raw.pin,
    disabled: raw.disabled,
    imsi: raw.imsi,
    createdAt: raw.created_at,
    registeredAt: raw.registered_at,
    lastSwapDate: raw.last_swap_date ?? null,
  };
}

function mapTransaction(raw: WireTransaction): Transaction {
  return {
    id: raw.id,
    amount: raw.amount / 100,
    fee: raw.fee / 100,
    currency: raw.currency,
    status: raw.status,
    transactionType: raw.transaction_type,
    from: raw.from ?? null,
    to: raw.to,
    notes: raw.notes ?? null,
    reversalOf: raw.reversal_of ?? null,
    createdAt: raw.created_at,
    updatedAt: raw.updated_at ?? null,
  };
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

const packageRuntimeBinaries = new Map<string, string>();

function resolveRuntimeBinary(explicitBinary?: string): string {
  const override = explicitBinary ?? process.env.PESA_BIN?.trim();
  if (override) {
    return override;
  }

  const platform = process.platform;
  const arch = process.arch;
  const supportedPlatforms = new Set(["linux", "darwin", "win32"]);
  const supportedArchitectures = new Set(["x64", "arm64"]);
  if (!supportedPlatforms.has(platform) || !supportedArchitectures.has(arch)) {
    throw new Error(
      `Pesa Playground test runtime does not support ${platform}-${arch}. Set PESA_BIN or pass pesaBin.`,
    );
  }

  const platformKey = `${platform}-${arch}`;
  const cached = packageRuntimeBinaries.get(platformKey);
  if (cached && existsSync(cached)) {
    return cached;
  }
  packageRuntimeBinaries.delete(platformKey);

  const packageName = `@pesa-playground/test-runtime-${platformKey}`;
  const executable = platform === "win32" ? "pesa-test-runtime.exe" : "pesa-test-runtime";
  try {
    const require = createRequire(import.meta.url);
    const manifestPath = require.resolve(`${packageName}/package.json`);
    const binaryPath = join(dirname(manifestPath), "bin", executable);
    if (existsSync(binaryPath)) {
      packageRuntimeBinaries.set(platformKey, binaryPath);
      return binaryPath;
    }
  } catch {
    // Fall through to the actionable missing-package error below.
  }

  throw new Error(
    `Could not find the Pesa Playground test runtime package '${packageName}'. Install it with @pesa-playground/test or set PESA_BIN / pesaBin.`,
  );
}

function mapBusinessOperator(raw: WireBusinessOperator): B2cOperator {
  return {
    id: raw.id,
    businessId: raw.business_id,
    username: raw.username,
    password: raw.password,
  };
}

function buildBootstrapOverride(options: StartPesaOptions): Json {
  const override: Json = {};

  if (options.business) {
    const business: Json = {};
    if (options.business.name !== undefined) business.name = options.business.name;
    if (options.business.shortCode !== undefined) business.shortCode = String(options.business.shortCode);
    if (options.business.workingBalance !== undefined) business.workingBalance = options.business.workingBalance;
    if (options.business.utilityBalance !== undefined) business.utilityBalance = options.business.utilityBalance;
    if (options.business.till !== undefined && options.business.till !== false) {
      if (options.business.till === true) {
        business.till = {};
      } else if (typeof options.business.till === "object") {
        const till: Json = {};
        const source = options.business.till;
        if (source.number !== undefined) till.number = String(source.number);
        if (source.responseType !== undefined) till.responseType = source.responseType;
        if (source.validationUrl !== undefined) till.validationUrl = source.validationUrl;
        if (source.confirmationUrl !== undefined) till.confirmationUrl = source.confirmationUrl;
        if (source.locationDescription !== undefined) till.locationDescription = source.locationDescription;
        business.till = till;
      } else {
        business.till = { number: String(options.business.till) };
      }
    }
    if (Object.keys(business).length > 0) override.business = business;
  }

  if (options.project) {
    const project: Json = {};
    if (options.project.name !== undefined) project.name = options.project.name;
    if (options.project.callbackUrl !== undefined) project.callbackUrl = options.project.callbackUrl;
    if (options.project.prefix !== undefined) project.prefix = options.project.prefix;
    if (options.project.simulationMode !== undefined) project.simulationMode = options.project.simulationMode;
    if (options.project.stkDelay !== undefined) project.stkDelay = options.project.stkDelay;
    if (options.project.txnDelay !== undefined) project.txnDelay = options.project.txnDelay;
    if (Object.keys(project).length > 0) override.project = project;
  }

  if (options.credentials) {
    const credentials: Json = {};
    if (options.credentials.consumerKey !== undefined) credentials.consumerKey = options.credentials.consumerKey;
    if (options.credentials.consumerSecret !== undefined) credentials.consumerSecret = options.credentials.consumerSecret;
    if (options.credentials.passkey !== undefined) credentials.passkey = options.credentials.passkey;
    if (Object.keys(credentials).length > 0) {
      override.project = { ...(override.project ?? {}), credentials };
    }
  }

  if (options.users) {
    const users: Json = {};
    if (options.users.count !== undefined) users.count = options.users.count;
    if (options.users.firstPhone !== undefined) users.firstPhone = String(options.users.firstPhone);
    if (options.users.balance !== undefined) users.balance = options.users.balance;
    if (options.users.pin !== undefined) users.pin = String(options.users.pin);
    if (options.users.explicit !== undefined) {
      users.explicit = options.users.explicit.map((user) => {
        const explicit: Json = {};
        if (user.name !== undefined) explicit.name = user.name;
        if (user.phone !== undefined) explicit.phone = String(user.phone);
        if (user.balance !== undefined) explicit.balance = user.balance;
        if (user.pin !== undefined) explicit.pin = String(user.pin);
        return explicit;
      });
    }
    if (Object.keys(users).length > 0) override.users = users;
  }

  if (options.sandbox) {
    const sandbox: Json = {};
    if (options.sandbox.host !== undefined) sandbox.host = options.sandbox.host;
    if (options.sandbox.port !== undefined) sandbox.port = options.sandbox.port;
    if (options.sandbox.autoStart !== undefined) sandbox.autoStart = options.sandbox.autoStart;
    if (Object.keys(sandbox).length > 0) override.sandbox = sandbox;
  }

  return override;
}

function mapBootstrapBusiness(raw: WireBootstrapBusiness): Business {
  const till = raw.till
    ? {
        id: raw.till.id,
        businessId: raw.till.businessId,
        tillNumber: raw.till.tillNumber,
        responseType: raw.till.responseType ?? null,
        validationUrl: raw.till.validationUrl ?? null,
        confirmationUrl: raw.till.confirmationUrl ?? null,
        locationDescription: raw.till.locationDescription ?? null,
        createdAt: raw.till.createdAt,
      }
    : undefined;
  return {
    id: raw.id,
    name: raw.name,
    shortCode: raw.shortCode,
    chargesAmount: raw.chargesAmount,
    workingBalance: raw.workingBalance,
    utilityBalance: raw.utilityBalance,
    till,
  };
}

export async function startPesa(options: StartPesaOptions = {}): Promise<Pesa> {
  const bin = resolveRuntimeBinary(options.pesaBin);
  const readyTimeoutMs = options.readyTimeoutMs ?? 30_000;
  const nodeBootstrap = buildBootstrapOverride(options);
  const runtimeEnv: NodeJS.ProcessEnv = {
    ...(options.env ?? process.env),
    PESA_BOOTSTRAP_OVERRIDE: JSON.stringify(nodeBootstrap),
  };
  const { runtime, ready } = await connectRuntime(bin, runtimeEnv, readyTimeoutMs);

  const state = {
    url: "",
    credentials: {
      consumerKey: "",
      consumerSecret: "",
      passkey: "",
      shortCode: "",
    } as PesaCredentials,
    business: null as unknown as Business,
    bootstrap: null as unknown as PesaBootstrap,
    projectId: 0,
  };
  let shortCodeCounter = 600000;
  let phoneCounter = 1;
  let stopping = false;
  let stopped = false;
  let inFlightActions = 0;
  let defaultStkResponse: StkDefaultResponse | null = null;
  let promptHandlerCount = 0;
  let handleDefaultStkResponse: ((envelope: EventEnvelope) => void) | undefined;
  let defaultB2bExpressResponse: B2bExpressDefaultResponse | null = null;
  let expressPromptHandlerCount = 0;
  let handleDefaultB2bExpressResponse: ((envelope: EventEnvelope) => void) | undefined;
  const eventHistory: EventEnvelope[] = [];
  let lastSeq = 0;
  const listeners = new Map<string, Set<EventHandler>>();
  const promptCache = new Map<string, B2bExpressPrompt>();

  const dispatchEvent = (envelope: EventEnvelope) => {
    if (envelope.seq !== undefined) {
      lastSeq = Math.max(lastSeq, envelope.seq);
    }
    eventHistory.push(envelope);
    if (eventHistory.length > 1024) {
      eventHistory.shift();
    }
    if (envelope.event === "stk_push") {
      handleDefaultStkResponse?.(envelope);
    } else if (envelope.event === "b2b_express_prompt") {
      handleDefaultB2bExpressResponse?.(envelope);
    }
    for (const key of [envelope.event, "*"]) {
      const entries = listeners.get(key);
      if (!entries) {
        continue;
      }
      for (const handler of [...entries]) {
        try {
          const result = handler(envelope);
          if (result instanceof Promise) {
            result.catch(() => {});
          }
        } catch {
          // Event listeners must not break the runtime event stream.
        }
      }
    }
  };

  runtime.onEvent(dispatchEvent);

  const invokeAction = async <T = unknown>(
    action: string,
    params?: unknown,
  ): Promise<T> => {
    if (stopping || stopped) {
      throw new PesaControlError("Pesa Playground test runtime is stopping", "runtime");
    }
    inFlightActions += 1;
    try {
      return await runtime.request<T>("action", { action, params: params ?? {} });
    } finally {
      inFlightActions -= 1;
    }
  };

  const actions = createContractActions(((action: string, params?: unknown) =>
    invokeAction(action, params)) as Invoke);

  const call = async <K extends ActionName>(
    action: K,
    params: ActionArgsMap[K] | null = null as ActionArgsMap[K] | null,
  ): Promise<ActionResultMap[K]> =>
    invokeAction<ActionResultMap[K]>(action, params ?? {});

  const resolveStk = async (checkoutId: string, result: UserResponse): Promise<boolean> =>
    actions.resolveStkPrompt(checkoutId, result);

  const resolveAccepted = async (
    checkoutId: string,
    userPhone: string | undefined,
    pin?: string,
  ): Promise<boolean> => {
    let acceptedPin = pin;
    if (acceptedPin === undefined && userPhone) {
      const user = await actions.getUserByPhone(userPhone);
      acceptedPin = user?.pin ?? "1234";
    }
    return resolveStk(checkoutId, { accepted: { pin: acceptedPin ?? "1234" } });
  };

  const makePrompt = (info: {
    checkoutId: string;
    projectId: number;
    userPhone: string;
    businessName: string;
    amount: number;
    requestedAt: string;
  }): StkPrompt => ({
    ...info,
    accept: (pin?: string) => resolveAccepted(info.checkoutId, info.userPhone, pin),
    cancel: () => resolveStk(info.checkoutId, "cancelled"),
    timeout: () => resolveStk(info.checkoutId, "timeout"),
    offline: () => resolveStk(info.checkoutId, "offline"),
    fail: (message: string) => resolveStk(info.checkoutId, { failed: message }),
  });

  const mapPendingPrompt = (raw: PendingStkPrompt): StkPrompt =>
    makePrompt({
      checkoutId: raw.checkout_id,
      projectId: raw.project_id,
      userPhone: raw.user_phone,
      businessName: raw.business_name,
      amount: raw.amount,
      requestedAt: raw.requested_at,
    });

  const applyDefaultResponse = (
    prompt: StkPrompt,
    response: StkDefaultResponse,
  ): Promise<boolean> => {
    const normalized = typeof response === "string" ? { type: response } : response;
    switch (normalized.type) {
      case "accept":
        return prompt.accept("pin" in normalized ? normalized.pin : undefined);
      case "cancel":
        return prompt.cancel();
      case "timeout":
        return prompt.timeout();
      case "offline":
        return prompt.offline();
      case "fail":
        return prompt.fail(
          "message" in normalized && normalized.message
            ? normalized.message
            : "Payment failed",
        );
    }
  };

  const createUserInternal = async (userOptions: UserOptions = {}): Promise<User> => {
    const name = userOptions.name ?? "Test User";
    const phone = String(userOptions.phone ?? `2547${String(phoneCounter++).padStart(8, "0")}`);
    const balance = userOptions.balance ?? 1000;
    const pin = String(userOptions.pin ?? "1234");
    const raw = await actions.createUser(name, phone, balance, pin);
    return mapUser(raw);
  };

  const createBusinessInternal = async (
    businessOptions: BusinessOptions = {},
  ): Promise<Business> => {
    const name = businessOptions.name ?? "Test Business";
    const shortCode = String(businessOptions.shortCode ?? shortCodeCounter++);
    const workingBalance = businessOptions.workingBalance ?? 1000;
    const utilityBalance = businessOptions.utilityBalance ?? 100;
    const raw = await actions.createBusiness({
      name,
      short_code: shortCode,
      initial_working_balance: workingBalance,
      initial_utility_balance: utilityBalance,
    });

    let till: TillAccount | undefined;
    const tillOption = businessOptions.till;
    if (tillOption !== undefined && tillOption !== false) {
      const tillConfig: TillOptions =
        tillOption === true
          ? {}
          : typeof tillOption === "object"
            ? tillOption
            : { number: tillOption };
      const tillNumber = toNumeric(tillConfig.number ?? shortCode, "till number");
      const tillRaw = await actions.createTillAccount({
        business_id: raw.id,
        till_number: tillNumber,
        response_type: tillConfig.responseType ?? "Completed",
        validation_url: tillConfig.validationUrl ?? null,
        confirmation_url: tillConfig.confirmationUrl ?? null,
        location_description: tillConfig.locationDescription ?? null,
      });
      till = mapTill(tillRaw);
    }

    return {
      id: raw.id,
      name: raw.name,
      shortCode: raw.short_code,
      chargesAmount: raw.charges_amount,
      workingBalance,
      utilityBalance,
      till,
    };
  };

  const applyBootstrapResult = (raw: WireBootstrapResult) => {
    shortCodeCounter = 600000;
    phoneCounter = 1;
    const business = mapBootstrapBusiness(raw.business);
    state.business = business;
    state.projectId = raw.project.id;
    state.url = (raw.sandbox?.url ?? "").replace(/\/+$/, "");
    state.credentials = raw.credentials;
    state.bootstrap = {
      business,
      project: raw.project,
      credentials: raw.credentials,
      sandbox: raw.sandbox ?? null,
      users: raw.users,
    };

    const shortCodeValue = Number(business.shortCode);
    if (Number.isInteger(shortCodeValue) && shortCodeValue >= 600000) {
      shortCodeCounter = shortCodeValue + 1;
    }
    for (const user of raw.users) {
      const match = /^2547(\d{8})$/.exec(user.phone);
      if (match) {
        phoneCounter = Math.max(phoneCounter, Number(match[1]) + 1);
      }
    }
  };

  if (!ready.bootstrap) {
    await runtime.stop();
    throw new Error("Pesa Playground test runtime did not return startup bootstrap state");
  }
  try {
    applyBootstrapResult(ready.bootstrap);
  } catch (error) {
    await runtime.stop();
    throw error;
  }

  function onEvent<K extends EventName>(
    event: K,
    handler: EventHandler<EventPayload<K>>,
  ): () => void;
  function onEvent(event: "*", handler: EventHandler): () => void;
  function onEvent(event: string, handler: EventHandler): () => void {
    const entries = listeners.get(event) ?? new Set();
    entries.add(handler);
    listeners.set(event, entries);
    return () => {
      entries.delete(handler);
      if (entries.size === 0) {
        listeners.delete(event);
      }
    };
  }

  const events: EventsResource = {
    on: onEvent,
    async since(cursor = 0) {
      return {
        cursor: lastSeq,
        events: eventHistory.filter((event) => (event.seq ?? 0) > cursor),
      };
    },
  };

  const stk: StkResource = {
    async pending() {
      const raw = await actions.listPendingStkPrompts();
      return raw.map(mapPendingPrompt);
    },
    async accept(checkoutId, pin) {
      let userPhone: string | undefined;
      if (pin === undefined) {
        const pending = await actions.listPendingStkPrompts();
        userPhone = pending.find((entry) => entry.checkout_id === checkoutId)?.user_phone;
      }
      return resolveAccepted(checkoutId, userPhone, pin);
    },
    cancel(checkoutId) {
      return resolveStk(checkoutId, "cancelled");
    },
    timeout(checkoutId) {
      return resolveStk(checkoutId, "timeout");
    },
    offline(checkoutId) {
      return resolveStk(checkoutId, "offline");
    },
    fail(checkoutId, message) {
      return resolveStk(checkoutId, { failed: message });
    },
    setDefaultResponse(response) {
      defaultStkResponse = response;
    },
    onPrompt(handler) {
      promptHandlerCount += 1;
      const unsubscribe = events.on("stk_push", async (envelope) => {
        const payload: StkpushEvent = envelope.payload;
        const prompt = makePrompt({
          checkoutId: payload.checkout_id,
          projectId: payload.project?.id ?? state.projectId,
          userPhone: payload.user?.phone ?? "",
          businessName: payload.business_name,
          amount: payload.amount,
          requestedAt: envelope.emitted_at ?? new Date().toISOString(),
        });
        await handler(prompt);
      });
      let active = true;
      return () => {
        if (!active) {
          return;
        }
        active = false;
        promptHandlerCount = Math.max(0, promptHandlerCount - 1);
        unsubscribe();
      };
    },
  };

  handleDefaultStkResponse = (envelope) => {
    if (promptHandlerCount > 0 || !defaultStkResponse) {
      return;
    }
    const response = defaultStkResponse;
    const payload = envelope.payload as StkpushEvent;
    const prompt = makePrompt({
      checkoutId: payload.checkout_id,
      projectId: payload.project?.id ?? state.projectId,
      userPhone: payload.user?.phone ?? "",
      businessName: payload.business_name,
      amount: payload.amount,
      requestedAt: envelope.emitted_at ?? new Date().toISOString(),
    });
    void applyDefaultResponse(prompt, response).catch(() => {});
  };

  handleDefaultB2bExpressResponse = (envelope) => {
    if (expressPromptHandlerCount > 0 || !defaultB2bExpressResponse) {
      return;
    }
    const response = defaultB2bExpressResponse;
    const prompt = makeB2bExpressPrompt(envelope.payload as PendingB2bExpressPrompt);
    promptCache.set(prompt.requestRefId, prompt);
    void applyDefaultB2bExpressResponse(prompt, response).catch(() => {});
  };

  const users: UsersResource = {
    create: createUserInternal,
    async list() {
      const raw = await actions.getUsers();
      return raw.map(mapUser);
    },
    async get(id) {
      const raw = await actions.getUser(id);
      return raw ? mapUser(raw) : null;
    },
    async findByPhone(phone) {
      const raw = await actions.getUserByPhone(phone);
      return raw ? mapUser(raw) : null;
    },
  };

  const transactions: TransactionsResource = {
    async recent(limit = 20) {
      const raw = await actions.getRecentTransactions(limit);
      return raw.map(mapTransaction);
    },
    async get(id) {
      const raw = await actions.getTransaction(id);
      return raw ? mapTransaction(raw) : null;
    },
    async waitFor(waitOptions = {}) {
      const timeoutMs = waitOptions.timeoutMs ?? 10_000;
      const pollMs = waitOptions.pollMs ?? 50;
      const deadline = Date.now() + timeoutMs;
      let phoneAccountId: number | undefined;
      if (waitOptions.phone) {
        const user = await users.findByPhone(waitOptions.phone);
        phoneAccountId = user?.id;
      }

      while (true) {
        const recent = await transactions.recent(50);
        const match = recent.find((transaction) => {
          if (waitOptions.amount !== undefined && transaction.amount !== waitOptions.amount) {
            return false;
          }
          if (waitOptions.status !== undefined && transaction.status !== waitOptions.status) {
            return false;
          }
          if (
            waitOptions.transactionType !== undefined &&
            transaction.transactionType !== waitOptions.transactionType
          ) {
            return false;
          }
          if (waitOptions.from !== undefined && transaction.from !== waitOptions.from) {
            return false;
          }
          if (waitOptions.to !== undefined && transaction.to !== waitOptions.to) {
            return false;
          }
          if (
            phoneAccountId !== undefined &&
            transaction.from !== phoneAccountId &&
            transaction.to !== phoneAccountId
          ) {
            return false;
          }
          return waitOptions.predicate ? waitOptions.predicate(transaction) : true;
        });
        if (match) {
          return match;
        }
        if (Date.now() >= deadline) {
          throw new PesaControlError(
            `Timed out waiting for transaction after ${timeoutMs}ms`,
            "timeout",
          );
        }
        await sleep(pollMs);
      }
    },
  };

  const accounting: AccountingResource = {
    async snapshot(options = {}) {
      const businessId = options.businessId ?? state.business.id;
      const rawBusiness = (await actions.getBusiness(
        businessId,
      )) as unknown as WireBusinessSummary;
      const rawUsers = await actions.getUsers();
      const selectedPhones = options.phones
        ? new Set(options.phones.map(String))
        : undefined;
      const snapshotUsers: Record<string, AccountingUser> = {};
      for (const rawUser of rawUsers) {
        if (selectedPhones && !selectedPhones.has(rawUser.phone)) {
          continue;
        }
        snapshotUsers[rawUser.phone] = {
          id: rawUser.account_id,
          name: rawUser.name,
          phone: rawUser.phone,
          balance: rawUser.balance / 100,
        };
      }
      return {
        business: {
          id: rawBusiness.id,
          name: rawBusiness.name,
          shortCode: rawBusiness.short_code,
          workingBalance: rawBusiness.mmf_account.balance / 100,
          utilityBalance: rawBusiness.utility_account.balance / 100,
          chargesAmount: rawBusiness.charges_amount / 100,
          workingAccountId: rawBusiness.mmf_account.account_id,
          utilityAccountId: rawBusiness.utility_account.account_id,
        },
        users: snapshotUsers,
      };
    },
    diff(before, after) {
      const users: Record<string, number> = {};
      for (const phone of Object.keys(before.users)) {
        const beforeUser = before.users[phone];
        const afterUser = after.users[phone];
        if (afterUser) {
          users[phone] = afterUser.balance - beforeUser.balance;
        }
      }
      return {
        business: {
          workingBalance:
            after.business.workingBalance - before.business.workingBalance,
          utilityBalance:
            after.business.utilityBalance - before.business.utilityBalance,
          chargesAmount: after.business.chargesAmount - before.business.chargesAmount,
        },
        users,
      };
    },
    expectDeltas(before, after, expected) {
      const delta = accounting.diff(before, after);
      const failures: string[] = [];
      const approxEqual = (left: number, right: number) =>
        Math.abs(left - right) < 1e-6;
      for (const field of [
        "workingBalance",
        "utilityBalance",
        "chargesAmount",
      ] as const) {
        const expectedValue = expected.business?.[field];
        if (expectedValue === undefined) continue;
        if (!approxEqual(delta.business[field], expectedValue)) {
          failures.push(
            `business.${field}: expected delta ${expectedValue}, got ${delta.business[field]}`,
          );
        }
      }
      for (const [phone, expectedDelta] of Object.entries(expected.users ?? {})) {
        if (!before.users[phone]) {
          failures.push(`user ${phone}: missing from before snapshot`);
          continue;
        }
        if (!after.users[phone]) {
          failures.push(`user ${phone}: missing from after snapshot`);
          continue;
        }
        const actualDelta = after.users[phone].balance - before.users[phone].balance;
        if (!approxEqual(actualDelta, expectedDelta)) {
          failures.push(
            `user ${phone}: expected delta ${expectedDelta}, got ${actualDelta}`,
          );
        }
      }
      if (failures.length > 0) {
        throw new Error(`Accounting delta mismatch:\n${failures.join("\n")}`);
      }
    },
  };

  const fetchSandboxAccessToken = async (): Promise<string> => {
    if (!state.url) {
      throw new PesaControlError("Sandbox is not running", "runtime");
    }
    const basic = Buffer.from(
      `${state.credentials.consumerKey}:${state.credentials.consumerSecret}`,
    ).toString("base64");
    const tokenResponse = await fetch(
      `${state.url}/oauth/v1/generate?grant_type=client_credentials`,
      { headers: { Authorization: `Basic ${basic}` } },
    );
    const tokenBody = (await tokenResponse.json().catch(() => ({}))) as Json;
    if (!tokenResponse.ok || typeof tokenBody.access_token !== "string") {
      throw new PesaControlError(
        `OAuth token request failed (${tokenResponse.status}): ${JSON.stringify(tokenBody)}`,
        "api",
      );
    }
    return tokenBody.access_token;
  };

  const b2c: B2cResource = {
    async setup(options = {}) {
      const businessId = options.businessId ?? state.business.id;
      const username = options.username ?? "test_operator";
      const password = options.password ?? "test_password";
      const rawBusiness = (await actions.getBusiness(
        businessId,
      )) as unknown as WireBusinessSummary;
      const rawOperator = await actions.createOperator({
        business_id: businessId,
        username,
        password,
      });
      const operator = mapBusinessOperator(rawOperator);
      const securityCredential = await actions.generateSecurityCredential(password);
      const shortCode = rawBusiness.short_code;
      return {
        businessId,
        shortCode,
        operator,
        securityCredential,
        async request(requestOptions) {
          if (!state.url) {
            throw new PesaControlError("Sandbox is not running", "runtime");
          }
          const accessToken = await fetchSandboxAccessToken();
          const timestamp = new Date().toISOString().replace(/[-:TZ.]/g, "").slice(0, 14);
          const passwordValue = Buffer.from(
            `${shortCode}${state.credentials.passkey}${timestamp}`,
          ).toString("base64");
          const requestBody = {
            OriginatorConversationID:
              requestOptions.originatorConversationId ?? `test-${Date.now()}`,
            InitiatorName: operator.username,
            SecurityCredential: securityCredential,
            CommandID: requestOptions.commandId ?? "BusinessPayment",
            Amount: requestOptions.amount.toFixed(2),
            PartyA: shortCode,
            PartyB: String(requestOptions.phone),
            Remarks: requestOptions.remarks ?? "Test B2C payout",
            QueueTimeOutURL:
              requestOptions.queueTimeoutUrl ?? requestOptions.resultUrl,
            ResultURL: requestOptions.resultUrl,
            Occassion: requestOptions.occasion ?? "",
          };
          const response = await fetch(`${state.url}/mpesa/b2c/v3/paymentrequest`, {
            method: "POST",
            headers: {
              Authorization: `Bearer ${accessToken}`,
              "content-type": "application/json",
            },
            body: JSON.stringify(requestBody),
          });
          const text = await response.text();
          let body: unknown = text;
          if (text.length > 0) {
            try {
              body = JSON.parse(text);
            } catch {
              body = text;
            }
          }
          return { status: response.status, ok: response.ok, body };
        },
      };
    },
  };

  const resolveB2bExpress = (
    requestRefId: string,
    result: B2bExpressPromptResponse,
  ): Promise<boolean> => actions.resolveB2bExpressPrompt(requestRefId, result);

  const resolveB2bExpressAccepted = async (
    requestRefId: string,
    merchantBusinessId: number,
    operatorId?: string,
    pin?: string,
  ): Promise<boolean> => {
    let acceptedOperatorId = operatorId;
    let acceptedPin = pin;
    if (acceptedOperatorId === undefined || acceptedPin === undefined) {
      const operators = await actions.getOperatorsByBusiness(merchantBusinessId);
      const selected =
        (acceptedOperatorId !== undefined
          ? operators.find((operator) => operator.username === acceptedOperatorId)
          : undefined) ??
        operators[0] ??
        { username: "admin", password: "admin" };
      acceptedOperatorId ??= selected.username;
      acceptedPin ??= selected.password;
    }
    return resolveB2bExpress(requestRefId, {
      accepted: {
        operator_id: acceptedOperatorId,
        pin: acceptedPin,
      },
    });
  };

  const makeB2bExpressPrompt = (raw: PendingB2bExpressPrompt): B2bExpressPrompt => ({
    requestRefId: raw.request_ref_id,
    projectId: raw.project_id,
    merchantBusinessId: raw.merchant_business_id,
    merchantBusinessName: raw.merchant_business_name,
    merchantTillNumber: raw.merchant_till_number,
    vendorName: raw.vendor_name,
    vendorPaybillNumber: raw.vendor_paybill_number,
    amount: raw.amount,
    paymentReference: raw.payment_reference,
    requestedAt: raw.requested_at,
    accept: (operatorId?: string, pin?: string) =>
      resolveB2bExpressAccepted(
        raw.request_ref_id,
        raw.merchant_business_id,
        operatorId,
        pin,
      ),
    cancel: () => resolveB2bExpress(raw.request_ref_id, "cancelled"),
    timeout: () => resolveB2bExpress(raw.request_ref_id, "timeout"),
    missingNominatedNumber: () =>
      resolveB2bExpress(raw.request_ref_id, "missing_nominated_number"),
    merchantKycFail: () => resolveB2bExpress(raw.request_ref_id, "merchant_kyc_fail"),
    networkError: () => resolveB2bExpress(raw.request_ref_id, "network_error"),
    ussdException: () => resolveB2bExpress(raw.request_ref_id, "ussd_exception"),
  });

  const applyDefaultB2bExpressResponse = (
    prompt: B2bExpressPrompt,
    response: B2bExpressDefaultResponse,
  ): Promise<boolean> => {
    const normalized = typeof response === "string" ? { type: response } : response;
    switch (normalized.type) {
      case "accept": {
        const acceptResponse = normalized as {
          type: "accept";
          operatorId?: string;
          pin?: string;
        };
        return prompt.accept(acceptResponse.operatorId, acceptResponse.pin);
      }
      case "cancel":
        return prompt.cancel();
      case "timeout":
        return prompt.timeout();
      case "missing_nominated_number":
        return prompt.missingNominatedNumber();
      case "merchant_kyc_fail":
        return prompt.merchantKycFail();
      case "network_error":
        return prompt.networkError();
      case "ussd_exception":
        return prompt.ussdException();
    }
  };

  const b2bExpress: B2bExpressResource = {
    async pending() {
      const raw = await actions.listPendingB2bExpressPrompts();
      return raw.map(makeB2bExpressPrompt);
    },
    accept(requestRefId, operatorId, pin) {
      const prompt = promptCache.get(requestRefId);
      if (prompt) {
        return prompt.accept(operatorId, pin);
      }
      return actions.listPendingB2bExpressPrompts().then((pending) => {
        const raw = pending.find((entry) => entry.request_ref_id === requestRefId);
        if (!raw) {
          return false;
        }
        return makeB2bExpressPrompt(raw).accept(operatorId, pin);
      });
    },
    cancel(requestRefId) {
      return resolveB2bExpress(requestRefId, "cancelled");
    },
    timeout(requestRefId) {
      return resolveB2bExpress(requestRefId, "timeout");
    },
    missingNominatedNumber(requestRefId) {
      return resolveB2bExpress(requestRefId, "missing_nominated_number");
    },
    merchantKycFail(requestRefId) {
      return resolveB2bExpress(requestRefId, "merchant_kyc_fail");
    },
    networkError(requestRefId) {
      return resolveB2bExpress(requestRefId, "network_error");
    },
    ussdException(requestRefId) {
      return resolveB2bExpress(requestRefId, "ussd_exception");
    },
    setDefaultResponse(response) {
      defaultB2bExpressResponse = response;
    },
    onPrompt(handler) {
      expressPromptHandlerCount += 1;
      const unsubscribe = events.on("b2b_express_prompt", async (envelope) => {
        const prompt = makeB2bExpressPrompt(envelope.payload as PendingB2bExpressPrompt);
        promptCache.set(prompt.requestRefId, prompt);
        await handler(prompt);
      });
      let active = true;
      return () => {
        if (!active) {
          return;
        }
        active = false;
        expressPromptHandlerCount = Math.max(0, expressPromptHandlerCount - 1);
        unsubscribe();
      };
    },
  };

  const b2b: B2bResource = {
    async setup(options = {}) {
      const businessId = options.businessId ?? state.business.id;
      const username = options.username ?? "test_b2b_operator";
      const password = options.password ?? "test_b2b_password";
      const rawBusiness = (await actions.getBusiness(
        businessId,
      )) as unknown as WireBusinessSummary;
      const rawOperator = await actions.createOperator({
        business_id: businessId,
        username,
        password,
      });
      const operator = mapBusinessOperator(rawOperator);
      const securityCredential = await actions.generateSecurityCredential(password);
      const shortCode = rawBusiness.short_code;
      return {
        businessId,
        shortCode,
        operator,
        securityCredential,
        async request(requestOptions) {
          if (!state.url) {
            throw new PesaControlError("Sandbox is not running", "runtime");
          }
          const accessToken = await fetchSandboxAccessToken();
          const requestBody: Json = {
            Initiator: operator.username,
            SecurityCredential: securityCredential,
            CommandID: requestOptions.commandId ?? "BusinessPayBill",
            SenderIdentifierType: "4",
            RecieverIdentifierType: "4",
            Amount: requestOptions.amount.toFixed(2),
            PartyA: shortCode,
            PartyB: String(requestOptions.partyB),
            AccountReference: requestOptions.accountReference ?? "",
            Remarks: requestOptions.remarks ?? "Test B2B payment",
            QueueTimeOutURL:
              requestOptions.queueTimeoutUrl ?? requestOptions.resultUrl,
            ResultURL: requestOptions.resultUrl,
          };
          if (requestOptions.requester !== undefined) {
            requestBody.Requester = requestOptions.requester;
          }
          if (requestOptions.occassion !== undefined) {
            requestBody.Occassion = requestOptions.occassion;
          }
          const response = await fetch(
            `${state.url}/mpesa/b2b/v1/paymentrequest`,
            {
              method: "POST",
              headers: {
                Authorization: `Bearer ${accessToken}`,
                "content-type": "application/json",
              },
              body: JSON.stringify(requestBody),
            },
          );
          const text = await response.text();
          let body: unknown = text;
          if (text.length > 0) {
            try {
              body = JSON.parse(text);
            } catch {
              body = text;
            }
          }
          return { status: response.status, ok: response.ok, body };
        },
      };
    },
    async kra() {
      const businesses = await actions.getBusinesses();
      const kra = businesses.find((business) => business.short_code === "572572");
      if (!kra) {
        throw new PesaControlError("Generated KRA business was not found", "runtime");
      }
      const raw = (await actions.getBusiness(
        kra.id,
      )) as unknown as WireBusinessSummary;
      return {
        id: raw.id,
        name: raw.name,
        shortCode: raw.short_code,
        chargesAmount: raw.charges_amount,
        workingBalance: raw.mmf_account.balance / 100,
        utilityBalance: raw.utility_account.balance / 100,
      };
    },
    express: b2bExpress,
  };

  type ResolvedC2bAccount = {
    businessId: number;
    shortCode: string;
    accountType: C2bAccountType;
    accountId: number;
    accountNumber: number;
    validationUrl?: string | null;
    confirmationUrl?: string | null;
  };

  const resolveC2bAccount = async (
    options: C2bSetupOptions,
  ): Promise<ResolvedC2bAccount> => {
    const businessId = options.businessId ?? state.business.id;
    const rawBusiness = (await actions.getBusiness(
      businessId,
    )) as unknown as WireBusinessSummary;
    const shortCode = rawBusiness.short_code;
    const accountType = options.accountType ?? "paybill";
    const accountNumber = Number(options.accountNumber ?? shortCode);
    if (!Number.isInteger(accountNumber) || accountNumber < 0) {
      throw new Error("C2B account number must be a non-negative integer");
    }
    if (accountType === "till") {
      const tills = await actions.getTillAccountsByBusinessId(businessId);
      const existing = tills.find((till) => till.till_number === accountNumber);
      if (existing) {
        return {
          businessId,
          shortCode,
          accountType,
          accountId: existing.id,
          accountNumber,
          validationUrl: existing.validation_url,
          confirmationUrl: existing.confirmation_url,
        };
      }
      const created = await actions.createTillAccount({
        business_id: businessId,
        till_number: accountNumber,
        response_type: options.responseType ?? "Completed",
        validation_url: null,
        confirmation_url: null,
        location_description: options.locationDescription ?? null,
      });
      return {
        businessId,
        shortCode,
        accountType,
        accountId: created.id,
        accountNumber,
        validationUrl: null,
        confirmationUrl: null,
      };
    }
    const paybills = await actions.getPaybillAccountsByBusinessId(businessId);
    const existing = paybills.find(
      (paybill) => paybill.paybill_number === accountNumber,
    );
    if (existing) {
      return {
        businessId,
        shortCode,
        accountType,
        accountId: existing.id,
        accountNumber,
        validationUrl: existing.validation_url,
        confirmationUrl: existing.confirmation_url,
      };
    }
    const created = await actions.createPaybillAccount({
      business_id: businessId,
      paybill_number: accountNumber,
      response_type: options.responseType ?? "Completed",
      validation_url: null,
      confirmation_url: null,
    });
    return {
      businessId,
      shortCode,
      accountType,
      accountId: created.id,
      accountNumber,
      validationUrl: null,
      confirmationUrl: null,
    };
  };

  const registerC2bUrls = async (
    options: C2bRegisterUrlsOptions,
  ): Promise<C2bRegisterUrlsResult> => {
    const resolved = await resolveC2bAccount(options);
    if (!state.url) {
      throw new PesaControlError("Sandbox is not running", "runtime");
    }
    const accessToken = await fetchSandboxAccessToken();
    const response = await fetch(`${state.url}/mpesa/c2b/v2/registerurl`, {
      method: "POST",
      headers: {
        Authorization: `Bearer ${accessToken}`,
        "content-type": "application/json",
      },
      body: JSON.stringify({
        ShortCode: resolved.accountNumber,
        ResponseType: options.responseType ?? "Completed",
        ConfirmationURL: options.confirmationUrl,
        ValidationURL: options.validationUrl,
      }),
    });
    const text = await response.text();
    let body: unknown = text;
    if (text.length > 0) {
      try {
        body = JSON.parse(text);
      } catch {
        body = text;
      }
    }
    if (!response.ok) {
      throw new PesaControlError(
        `C2B register URL failed (${response.status}): ${JSON.stringify(body)}`,
        "api",
      );
    }
    return {
      businessId: resolved.businessId,
      shortCode: resolved.shortCode,
      accountType: resolved.accountType,
      accountId: resolved.accountId,
      accountNumber: resolved.accountNumber,
      response: body,
    };
  };

  const c2b: C2bResource = {
    registerUrls: registerC2bUrls,
    async setup(options = {}) {
      const resolved = await resolveC2bAccount(options);
      const validationUrl = options.validationUrl ?? undefined;
      const confirmationUrl = options.confirmationUrl ?? undefined;
      if (
        (validationUrl !== undefined || confirmationUrl !== undefined) &&
        (validationUrl === undefined || confirmationUrl === undefined)
      ) {
        throw new Error(
          "C2B setup requires both validationUrl and confirmationUrl when registering callbacks",
        );
      }
      if (
        validationUrl !== undefined &&
        confirmationUrl !== undefined &&
        !(
          resolved.validationUrl === validationUrl &&
          resolved.confirmationUrl === confirmationUrl
        )
      ) {
        await registerC2bUrls({
          businessId: resolved.businessId,
          accountType: resolved.accountType,
          accountNumber: resolved.accountNumber,
          validationUrl,
          confirmationUrl,
          responseType: options.responseType,
        });
      }
      return {
        businessId: resolved.businessId,
        shortCode: resolved.shortCode,
        accountType: resolved.accountType,
        accountId: resolved.accountId,
        accountNumber: resolved.accountNumber,
        async pay(payOptions) {
          await actions.lipa({
            user_phone: String(payOptions.phone),
            amount: Math.round(payOptions.amount * 100),
            payment_type: options.accountType === "till" ? "Till" : "Paybill",
            business_number: resolved.accountNumber,
            account_number:
              options.accountType === "till"
                ? null
                : (payOptions.accountReference ?? "TEST"),
          });
        },
      };
    },
  };

  const startSandbox = (
    projectId: number,
    sandboxOptions: { host?: string; port?: number } = {},
  ) =>
    actions.startSandbox(projectId, sandboxOptions.host ?? null, sandboxOptions.port ?? null);

  const stopSandbox = async (projectId: number) => {
    await actions.stopSandbox(projectId);
  };

  const createProject = (input: CreateProject) => actions.createProject(input);

  const health = () => runtime.request<HealthResponse>("health");

  const idle = async (): Promise<IdleStatus> => {
    const status = await runtime.request<WireIdleStatus>("status");
    return {
      idle: status.idle && inFlightActions === 0,
      pendingActions: inFlightActions,
      activeJobs: status.active_jobs,
      pendingStkPrompts: status.pending_stk_prompts,
      pendingB2bExpressPrompts: status.pending_b2b_express_prompts,
      pendingTransactionJobs: status.pending_transaction_jobs,
    };
  };

  const waitForIdle = async (idleOptions: IdleWaitOptions = {}): Promise<IdleStatus> => {
    const timeoutMs = idleOptions.timeoutMs ?? 10_000;
    const pollMs = idleOptions.pollMs ?? 25;
    const deadline = Date.now() + timeoutMs;
    while (true) {
      const status = await idle();
      if (status.idle) {
        return status;
      }
      if (Date.now() >= deadline) {
        throw new PesaControlError(
          `Timed out waiting for Pesa Playground runtime to become idle after ${timeoutMs}ms`,
          "timeout",
        );
      }
      await sleep(pollMs);
    }
  };

  const reset = async () => {
    listeners.clear();
    defaultStkResponse = null;
    promptHandlerCount = 0;
    defaultB2bExpressResponse = null;
    expressPromptHandlerCount = 0;
    promptCache.clear();
    eventHistory.length = 0;
    lastSeq = 0;
    const raw = await runtime.request<WireBootstrapResult | null>("reset");
    if (raw) {
      applyBootstrapResult(raw);
    }
  };

  const stop = async () => {
    if (stopped || stopping) {
      return;
    }
    stopping = true;
    listeners.clear();
    await runtime.stop();
    stopped = true;
  };

  return {
    ...actions,
    get url() {
      return state.url;
    },
    get credentials() {
      return state.credentials;
    },
    get business() {
      return state.business;
    },
    get bootstrap() {
      return state.bootstrap;
    },
    accounting,
    b2b,
    b2c,
    c2b,
    users,
    transactions,
    stk,
    events,
    createBusiness: createBusinessInternal,
    createUser: createUserInternal,
    call,
    health,
    startSandbox,
    stopSandbox,
    createProject,
    idle,
    waitForIdle,
    reset,
    stop,
  };
}
