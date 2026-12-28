# Pesa Playground Test Client

Node/TypeScript test helpers for running Pesa Playground alongside your own tests, including Vitest, Playwright, and Node's built-in test runner.

Start an isolated runtime, create sandbox resources programmatically, hook events and STK Push or B2B Express Checkout prompts, and wait for background work. Your test framework owns assertions, test flow, and lifecycle callbacks.

## Quick start

`startPesa()` creates a business, project, and sandbox automatically and returns the sandbox URL and M-Pesa credentials:

```ts
import { startPesa } from "@pesa-playground/test";

const pesa = await startPesa();

try {
  // Configure the app under test with pesa.url and pesa.credentials.
  const user = await pesa.createUser({
    name: "Alice",
    phone: "254700000111",
    balance: 500,
    pin: "1234",
  });

  pesa.stk.onPrompt(async (prompt) => {
    if (prompt.amount > 1000) {
      await prompt.fail("Insufficient funds");
    } else {
      await prompt.accept();
    }
  });

  // The app under test sends requests to pesa.url.
  const transaction = await pesa.transactions.waitFor({
    amount: 150,
    phone: user.phone,
  });
  console.log(transaction.status);
} finally {
  await pesa.stop();
}
```

## API

- `startPesa(options)` starts an isolated runtime, waits until it is ready, and returns a provisioned sandbox.
- `pesa.url`: sandbox HTTP base URL.
- `pesa.credentials`: `{ consumerKey, consumerSecret, passkey, shortCode, tillNumber? }`.
- `pesa.business`: the default provisioned business.
- `pesa.bootstrap`: resolved startup bootstrap manifest with `business`, `project`, `credentials`, `sandbox`, and `users`.
- `pesa.accounting`: `snapshot({ businessId?, phones? })`, `diff(before, after)`, and `expectDeltas(before, after, expected)` for balance accounting assertions in KES.
- `pesa.b2b.setup({ businessId?, username?, password? })`: create a B2B operator, generate its `SecurityCredential`, and return a `request(...)` helper for B2B payment request API calls.
- `pesa.b2b.kra()`: return the generated KRA business with shortcode `572572` and its current sandbox balances.
- `pesa.b2b.express`: handle paying merchant prompts for B2B Express Checkout with `onPrompt(...)`, `setDefaultResponse(...)`, `pending()`, and manual resolution methods.
- `pesa.b2c.setup({ businessId?, username?, password? })`: create a B2C operator, generate its `SecurityCredential`, and return a `request(...)` helper for B2C payout API calls.
- `pesa.c2b.setup({ businessId?, accountType?, accountNumber?, validationUrl?, confirmationUrl?, responseType?, locationDescription? })`: prepare a paybill or till account, optionally register the application callback URLs, and return a `pay(...)` helper for C2B payments.
- `pesa.c2b.registerUrls({ businessId?, accountType?, accountNumber?, validationUrl, confirmationUrl, responseType? })`: register the application's C2B validation and confirmation URLs through the sandbox register URL API.
- `pesa.createBusiness({ name, shortCode, workingBalance, utilityBalance, till })`
- `pesa.createUser({ name, phone, balance, pin })`
- `pesa.users`: `create`, `list`, `get`, `findByPhone`
- `pesa.transactions`: `recent`, `get`, `waitFor`
- `pesa.stk`: `pending`, `accept`, `cancel`, `timeout`, `offline`, `fail`, `setDefaultResponse`, `onPrompt`
- `pesa.events`: `on`, `since`
- `pesa.idle()`: inspect pending actions, active background jobs, pending STK Push and B2B Express Checkout prompts, and pending transaction jobs.
- `pesa.waitForIdle({ timeoutMs?, pollMs? })`: wait until background work, pending prompts, and actions have settled.
- `pesa.reset()`: clear all stored runtime data, event history, registered handlers, default STK responses, and default B2B Express responses, then reapply the startup bootstrap configuration.
- `pesa.stop()`: stop the runtime process.

The full contract is exposed directly as typed methods on `pesa` as well, for
example `pesa.getUsers()`, `pesa.getProjects()`, and `pesa.transfer(...)`.
Contract actions that have cleaner convenience wrappers above (`createBusiness`,
`createUser`, `createProject`, `startSandbox`, and `stopSandbox`) keep the
high-level signatures; use `pesa.call("create_business", ...)` for the raw
contract form of those actions.

The runtime client and action/event types are generated from the shared
Pesa Playground contract. `pesa.call` is typed against the same action and result
maps, and the generated contract is also available from
`@pesa-playground/test/contract`.

Additional runtime access is available directly on `pesa` when needed: `call`, `health`, `startSandbox`, `stopSandbox`, and `createProject`.

```ts
const health = await pesa.health();
const projects = await pesa.call("get_projects", {});
```

## Options

`startPesa` accepts:

- `sandbox`: `{ host?, port?, autoStart? }` for the sandbox HTTP server.
- `business`: defaults for the auto-provisioned business, including optional `till`.
- `project`: defaults for the auto-provisioned project. `txnDelay` sets a project-specific transaction engine delay override; omit it to use the global setting.
- `credentials`: fixed `{ consumerKey?, consumerSecret?, passkey? }` credentials for the provisioned project.
- `users`: deterministic user bootstrap with `{ count?, firstPhone?, balance?, pin?, explicit? }`.
- `pesaBin`: path to the Pesa Playground test runtime binary. Development override for `PESA_BIN`. Otherwise the matching `@pesa-playground/test-runtime-*` platform package is resolved.
- `env`: environment passed to the runtime process.
- `readyTimeoutMs`: startup readiness timeout.

Programmatic options override environment variables. `startPesa()` also reads the
shared bootstrap environment variables directly, so a test runner and an
external process can use the same values. The Node client writes explicit
options as `PESA_BOOTSTRAP_OVERRIDE` for the runtime and returns the resolved
manifest as `pesa.bootstrap`.

## Separate process and environment setup

When the application under test runs in another process or container, configure
both sides with the same environment values before starting:

```bash
export PESA_SHORTCODE=600001
export PESA_CONSUMER_KEY=fixed-consumer-key
export PESA_CONSUMER_SECRET=fixed-consumer-secret
export PESA_PASSKEY=fixed-passkey
export PESA_SANDBOX_PORT=8100
export PESA_USER_COUNT=2
export PESA_FIRST_USER_PHONE=254700000111
export PESA_USER_BALANCE=1000
export PESA_USER_PIN=1234
```

Then start the test runtime without extra options:

```ts
const pesa = await startPesa();
// pesa.url is http://127.0.0.1:8100
// pesa.credentials matches the environment values
// pesa.bootstrap.users lists the generated users and IDs
```

The same variables can start `pesa serve`, the Docker image, or
`pesa-test-runtime`. Full JSON configuration via `PESA_BOOTSTRAP` or
`PESA_BOOTSTRAP_FILE`, flat variable names, precedence rules, and manifest
output are documented in the [Pesa Playground CLI README](https://github.com/OmentaElvis/pesa-playground/blob/master/crates/pesa-cli/README.md#startup-bootstrap-configuration).

`reset()` reapplies the same bootstrap configuration, so the configured
shortcode, credentials, sandbox port, and generated or explicit users are
restored between tests.

## B2C payouts and C2B payments

### B2C payout setup

`pesa.b2c.setup()` prepares the sandbox side of a B2C integration. It creates a business operator, generates the encrypted `SecurityCredential`, and returns the shortcode and operator details needed by the application under test. The application under test makes the B2C API call to `pesa.url` with its own `ResultURL` and `QueueTimeOutURL`, then handles the result callback in its own server.

```ts
/*
Scenario: a customer requests a withdrawal from their application wallet.
Your application pays the customer through the B2C API, sending funds to the
customer's M-Pesa account, and marks the withdrawal as paid when its ResultURL
callback arrives. This test checks that the payout reaches the customer's
M-Pesa account and that sandbox accounting matches the disbursement.
*/
import { startPesa } from "@pesa-playground/test";

const pesa = await startPesa();

try {
  const user = await pesa.createUser({
    name: "Payout User",
    phone: "254700001101",
    balance: 500,
    pin: "1234",
  });

  const b2c = await pesa.b2c.setup();
  // Configure the application under test with:
  // sandboxUrl: pesa.url
  // credentials: pesa.credentials
  // shortCode: b2c.shortCode
  // operator: b2c.operator
  // securityCredential: b2c.securityCredential

  const before = await pesa.accounting.snapshot({ phones: [user.phone] });
  // Replace yourApp with the API or client for your application under test.
  const withdrawal = await yourApp.requestWithdrawal({
    sandboxUrl: pesa.url,
    credentials: pesa.credentials,
    businessShortCode: b2c.shortCode,
    operator: b2c.operator,
    securityCredential: b2c.securityCredential,
    phone: user.phone,
    amount: 100,
  });

  const transaction = await pesa.transactions.waitFor({
    phone: user.phone,
    amount: 100,
  });
  await pesa.waitForIdle();
  await yourApp.waitForWithdrawalStatus(withdrawal.id, "paid");

  const after = await pesa.accounting.snapshot({ phones: [user.phone] });
  pesa.accounting.expectDeltas(before, after, {
    business: {
      utilityBalance: -100,
      chargesAmount: -transaction.fee,
    },
    users: {
      [user.phone]: 100,
    },
  });
} finally {
  await pesa.stop();
}
```

`b2c.request(...)` is also available on the setup result for direct sandbox API tests where the test itself is acting as the B2C API caller. In an application integration test, the application under test makes the API call and receives the result at its own `ResultURL`.

### C2B payment setup

In a C2B integration, the application under test owns the validation and confirmation endpoints. In normal operation the application registers those URLs during startup. For tests that start from a fresh sandbox runtime, either pass the application's callback URLs to `pesa.c2b.setup(...)` or call `pesa.c2b.registerUrls(...)` so the sandbox knows where to send validation and confirmation callbacks.

Registration follows the sandbox register URL API. On an already registered account, calling `registerUrls` again returns the already-registered error. `c2b.setup()` skips registration when the account already has the exact same validation and confirmation URLs.

```ts
/*
Scenario: a tenant pays rent through a paybill using the room number as the
account reference. The rent application exposes validation and confirmation
endpoints: validation checks that the room number is valid, and confirmation
records the rent payment. Pesa Playground calls those endpoints while the
simulated customer payment runs.
*/
const pesa = await startPesa();

try {
  const payer = await pesa.createUser({
    name: "Tenant",
    phone: "254700001102",
    balance: 500,
    pin: "1234",
  });

  // Validation checks the room number, and confirmation records the rent payment.
  // Replace these URLs with the callback endpoints of the rent application.
  const c2b = await pesa.c2b.setup({
    validationUrl: "http://127.0.0.1:4000/c2b/validation",
    confirmationUrl: "http://127.0.0.1:4000/c2b/confirmation",
  });
  const before = await pesa.accounting.snapshot({ phones: [payer.phone] });
  await c2b.pay({
    phone: payer.phone,
    amount: 100,
    accountReference: "ROOM-12",
  });

  const transaction = await pesa.transactions.waitFor({
    phone: payer.phone,
    amount: 100,
  });
  await pesa.waitForIdle();

  // Replace yourApp with the API or database used by the rent application.
  await yourApp.assertRentPaymentRecorded("ROOM-12", 100);

  const after = await pesa.accounting.snapshot({ phones: [payer.phone] });
  pesa.accounting.expectDeltas(before, after, {
    business: { utilityBalance: 100 },
    users: {
      [payer.phone]: -(100 + transaction.fee),
    },
  });
} finally {
  await pesa.stop();
}
```

For till payments, pass `accountType: "till"` and the till account number to `pesa.c2b.setup()` or `pesa.c2b.registerUrls()`. The validation and confirmation URLs should be the endpoints exposed by the application under test. `pesa.accounting.expectDeltas` throws when a configured business or user delta differs from the expected amount; use `pesa.accounting.diff(before, after)` when you want raw deltas for your test framework's assertions.

## B2B supplier payment

`pesa.b2b.setup()` prepares the sandbox side of a B2B payment integration. It creates a business operator, generates the encrypted `SecurityCredential`, and returns the shortcode and operator details needed by the application under test. The application under test makes the B2B API call to `pesa.url` with its own `ResultURL` and `QueueTimeOutURL`, then handles the result callback in its own server.

```ts
/*
Scenario: a business pays a supplier paybill from its working account.
Your application submits the B2B payment through the payment request API and
marks the supplier invoice as paid when its ResultURL callback arrives. This
test checks that the supplier utility account receives the payment and that the
sender working balance and charges match the disbursement.
*/
import { startPesa } from "@pesa-playground/test";

const pesa = await startPesa();

try {
  const supplier = await pesa.createBusiness({
    name: "Supplier Business",
    shortCode: "600888",
    workingBalance: 0,
    utilityBalance: 0,
  });

  const b2b = await pesa.b2b.setup();
  const beforeSender = await pesa.accounting.snapshot();
  const beforeSupplier = await pesa.accounting.snapshot({ businessId: supplier.id });

  // Replace yourApp with the API or client for your application under test.
  const invoice = await yourApp.paySupplierInvoice({
    sandboxUrl: pesa.url,
    credentials: pesa.credentials,
    shortCode: b2b.shortCode,
    operator: b2b.operator,
    securityCredential: b2b.securityCredential,
    commandId: "BusinessPayBill",
    partyB: supplier.shortCode,
    amount: 250,
    accountReference: "INV-001",
    resultUrl: "http://127.0.0.1:4000/b2b/result",
  });

  const transaction = await pesa.transactions.waitFor({
    amount: 250,
    transactionType: "b2b_payment",
  });
  await pesa.waitForIdle();
  await yourApp.waitForSupplierInvoiceStatus(invoice.id, "paid");

  const afterSender = await pesa.accounting.snapshot();
  const afterSupplier = await pesa.accounting.snapshot({ businessId: supplier.id });
  pesa.accounting.expectDeltas(beforeSender, afterSender, {
    business: {
      workingBalance: -250,
      chargesAmount: -transaction.fee,
    },
  });
  pesa.accounting.expectDeltas(beforeSupplier, afterSupplier, {
    business: { utilityBalance: 250 },
  });
} finally {
  await pesa.stop();
}
```

`b2b.request(...)` is also available on the setup result for direct sandbox API tests where the test itself is acting as the B2B API caller. In an application integration test, the application under test makes the API call and receives the result at its own `ResultURL`.

Use `BusinessPayBill` with a registered paybill number, `BusinessBuyGoods` with a registered till number, or `BusinessPayToBulk` with a business shortcode. The request helper sends the documented `RecieverIdentifierType` and optional `Occassion` wire field names exactly.

B2B transactions can be queried with the general Transaction Status API using the callback `TransactionID` or the initial response `OriginatorConversationID` as `OriginalConversationID`. Use the general Balance Query API with the sender or recipient shortcode to check the B2B working balance, utility balance, and charges account.

### B2B Express Checkout

In a B2B Express Checkout integration, the application under test is the vendor. It starts a USSD push that asks a paying merchant to send funds from the merchant's till to the vendor's paybill. Pesa Playground simulates the paying merchant and its operator prompt, and the application under test receives the result at its own `callbackUrl`.

```ts
/*
Scenario: a vendor's billing application collects an invoice payment through
B2B Express Checkout. Your application starts a USSD push asking a paying
merchant to pay an invoice from their till into the vendor's paybill, and marks
the invoice as paid when its callback arrives. This test checks that the paying
merchant is debited, the vendor business receives the payment, and the
application records the callback.
*/
import { startPesa } from "@pesa-playground/test";

const pesa = await startPesa();

try {
  const merchant = await pesa.createBusiness({
    name: "Paying Merchant",
    shortCode: "7777801",
    workingBalance: 500,
    till: { number: 7777803 },
  });

  // Replace yourApp with the API or client for your application under test.
  const vendor = pesa.business;

  const beforeMerchant = await pesa.accounting.snapshot({ businessId: merchant.id });
  const beforeVendor = await pesa.accounting.snapshot({ businessId: vendor.id });

  pesa.b2b.express.onPrompt(async (prompt) => {
    // The paying merchant's operator authorizes the USSD prompt.
    // Omit credentials to use the paying business's first operator.
    await prompt.accept();
  });

  const invoice = await yourApp.requestExpressCheckout({
    sandboxUrl: pesa.url,
    credentials: pesa.credentials,
    primaryShortCode: merchant.till!.tillNumber,
    receiverShortCode: vendor.shortCode,
    amount: 125,
    paymentRef: "INV-EXPRESS-001",
    partnerName: "Vendor Supplies",
    callbackUrl: "http://127.0.0.1:4000/b2b-express/result",
  });

  const transaction = await pesa.transactions.waitFor({
    amount: 125,
    transactionType: "b2b_express_checkout",
  });
  await pesa.waitForIdle();
  await yourApp.waitForExpressInvoiceStatus(invoice.id, "paid");

  const afterMerchant = await pesa.accounting.snapshot({ businessId: merchant.id });
  const afterVendor = await pesa.accounting.snapshot({ businessId: vendor.id });
  pesa.accounting.expectDeltas(beforeMerchant, afterMerchant, {
    business: {
      workingBalance: -125,
      chargesAmount: -transaction.fee,
    },
  });
  pesa.accounting.expectDeltas(beforeVendor, afterVendor, {
    business: { utilityBalance: 125 },
  });
} finally {
  await pesa.stop();
}
```

The application under test initiates the request to `POST /v1/ussdpush/get-msisdn` using `pesa.url` and `pesa.credentials`, and receives the callback at its own `callbackUrl`.

Prompt objects expose `requestRefId`, `merchantBusinessId`, `merchantBusinessName`, `merchantTillNumber`, `vendorName`, `vendorPaybillNumber`, `amount`, `paymentReference`, `requestedAt`, and resolution methods:

- `accept(operatorId?, pin?)`: validate the operator ID and PIN for the paying business and complete the transfer. Omit both values to use the business's first operator.
- `cancel()`: resolve with the documented `4001` cancellation.
- `timeout()`: simulate no merchant response.
- `missingNominatedNumber()`: resolve with `4104`.
- `merchantKycFail()`: resolve with `4102`.
- `networkError()`: resolve with `4201`.
- `ussdException()`: resolve with `4203`.

Set a default when every prompt should receive the same response:

```ts
pesa.b2b.express.setDefaultResponse("accept");
pesa.b2b.express.setDefaultResponse("cancel");
pesa.b2b.express.setDefaultResponse({ type: "accept", operatorId: "admin", pin: "admin" });
pesa.b2b.express.setDefaultResponse(null);
```

When a default response is set and no `onPrompt` handler is registered, each new prompt is answered automatically with that response. Registered `onPrompt` handlers take precedence. `reset()` clears the default response and unsubscribes registered handlers.

Manual controls are available when a test needs to inspect pending prompts first: `pending()`, `accept(requestRefId, operatorId?, pin?)`, `cancel(requestRefId)`, `timeout(requestRefId)`, `missingNominatedNumber(requestRefId)`, `merchantKycFail(requestRefId)`, `networkError(requestRefId)`, and `ussdException(requestRefId)`.

### Tax remittance

Pesa Playground automatically provisions the KRA business with shortcode `572572`. `b2b.setup()` prepares the operator and `SecurityCredential` that the application under test needs to submit a `PayTaxToKRA` request to `/mpesa/b2b/v1/remittax`.

```ts
/*
Scenario: an accounting application remits monthly tax to KRA for a business.
Your application builds the Tax Remittance request for a PRN and sends it to
the sandbox with its own ResultURL. When the ResultURL callback arrives, the
application marks the tax obligation as paid. This test checks that the
application records the payment and that sandbox accounting reflects the
remittance to the generated KRA account.
*/
import { startPesa } from "@pesa-playground/test";

const pesa = await startPesa();

try {
  const b2b = await pesa.b2b.setup();
  const kra = await pesa.b2b.kra();

  const beforeSender = await pesa.accounting.snapshot();
  const beforeKra = await pesa.accounting.snapshot({ businessId: kra.id });

  // Replace yourApp with the API or client for your accounting application.
  const filing = await yourApp.remitTax({
    sandboxUrl: pesa.url,
    credentials: pesa.credentials,
    shortCode: b2b.shortCode,
    operator: b2b.operator,
    securityCredential: b2b.securityCredential,
    amount: 125,
    accountReference: "PRN1234XN",
    resultUrl: "http://127.0.0.1:4000/tax/result",
  });

  const transaction = await pesa.transactions.waitFor({
    amount: 125,
    transactionType: "tax_remittance",
  });
  await pesa.waitForIdle();
  await yourApp.waitForTaxRemittanceStatus(filing.id, "paid");

  const afterSender = await pesa.accounting.snapshot();
  const afterKra = await pesa.accounting.snapshot({ businessId: kra.id });
  pesa.accounting.expectDeltas(beforeSender, afterSender, {
    business: { workingBalance: -125, chargesAmount: -transaction.fee },
  });
  pesa.accounting.expectDeltas(beforeKra, afterKra, {
    business: { utilityBalance: 125 },
  });
} finally {
  await pesa.stop();
}
```

The application under test makes the Tax Remittance API call and receives the result at its own `ResultURL`.

The sandbox also exposes `POST /mpesa/stkpushquery/v1/query` for STK Push status checks and `POST /mpesa/c2b/v2/simulate` for C2B payment simulation. The application under test calls those endpoints directly using `pesa.url` and `pesa.credentials`.

## Test lifecycle

Keep one `Pesa` instance when tests should share a runtime. Call `startPesa()` once in setup, keep the resolved object, call `reset()` between tests, and call `stop()` during teardown.

- Start once: `pesa = await startPesa()`.
- Reset between tests: `await pesa.reset()`.
- Wait for background work before assertions or reset: `await pesa.waitForIdle()`.
- Stop at teardown: `await pesa.stop()`.

`startPesa()` resolves only after the runtime is ready and the default business, project, and sandbox are provisioned. Calling it again starts a separate isolated runtime with its own port and memory database.

`reset()` clears all stored runtime data on the same runtime process, including created users, transactions, ledger accounts, businesses, projects, API logs, callbacks, and running sandboxes. It also clears recorded event history, registered event and prompt handlers, any default STK response, and any default B2B Express response. It then provisions a fresh default business, project, and sandbox.

Pending prompts and background work are not cancelled by `reset()`. Resolve outstanding prompts or call `await pesa.waitForIdle()` before resetting when a test may leave work running.

Each runtime process is memory-only and isolated from other runtimes, so separate instances can run in parallel with separate ports.

## Vitest example

```ts
import { afterAll, beforeAll, beforeEach, describe, expect, test } from "vitest";
import { startPesa, type Pesa } from "@pesa-playground/test";

let pesa: Pesa;

beforeAll(async () => {
  pesa = await startPesa();
});

beforeEach(async () => {
  await pesa.reset();
});

afterAll(async () => {
  await pesa.stop();
});

describe("checkout", () => {
  test("accepts an STK prompt and completes payment", async () => {
    const user = await pesa.createUser({
      name: "Alice",
      phone: "254700000111",
      balance: 500,
      pin: "1234",
    });

    pesa.stk.onPrompt((prompt) => prompt.accept());

    const response = await yourApp.checkout({
      sandboxUrl: pesa.url,
      credentials: pesa.credentials,
      phone: user.phone,
      amount: 150,
    });

    expect(response.status).toBe(200);
    const transaction = await pesa.transactions.waitFor({
      amount: 150,
      phone: user.phone,
    });
    expect(transaction.status).toBe("completed");
  });
});
```

## Playwright example

```ts
import { expect, test } from "@playwright/test";
import { startPesa, type Pesa } from "@pesa-playground/test";

test.describe("checkout", () => {
  let pesa: Pesa;

  test.beforeAll(async () => {
    pesa = await startPesa();
  });

  test.beforeEach(async () => {
    await pesa.reset();
  });

  test.afterAll(async () => {
    await pesa.stop();
  });

  test("shows the STK prompt result in the app", async ({ page }) => {
    const user = await pesa.createUser({
      name: "Alice",
      phone: "254700000111",
      balance: 500,
      pin: "1234",
    });

    pesa.stk.onPrompt((prompt) => prompt.accept());

    await page.goto(`/checkout?phone=${user.phone}`);
    await yourAppConfigureForTest(page, {
      sandboxUrl: pesa.url,
      credentials: pesa.credentials,
    });
    await page.getByRole("button", { name: "Pay" }).click();

    await expect(page.getByText("Payment successful")).toBeVisible();
    const transaction = await pesa.transactions.waitFor({
      amount: 150,
      phone: user.phone,
    });
    expect(transaction.status).toBe("completed");
  });
});
```

## STK prompts

Prompt behavior can be configured globally in Pesa Playground settings or overridden per project. In manual mode, prompts stay pending until the UI, CLI, MCP server, or test client resolves them. In automatic mode, the runtime resolves matching prompts after the configured delay or prompt timeout without requiring a UI interaction or test client handler.

When a realistic project receives an STK push, the runtime emits `stk_push` and waits for a prompt response. Use `pesa.stk.onPrompt(handler)` to register a handler for each prompt. It returns an unsubscribe function.

The handler receives a `StkPrompt` with these fields:

- `checkoutId`: string identifying the prompt.
- `projectId`: numeric project ID.
- `userPhone`: phone number of the sandbox user receiving the prompt.
- `businessName`: business name for the transaction.
- `amount`: transaction amount as a number.
- `requestedAt`: ISO timestamp for the prompt.

The prompt exposes one resolution method for each possible user response:

- `accept(pin?)`: accept the prompt and complete the transaction. Omit `pin` to use the sandbox user's configured PIN. Pass a PIN to test PIN validation or override the configured value.
- `cancel()`: simulate the user cancelling the prompt.
- `timeout()`: simulate no response from the user.
- `offline()`: simulate the phone being offline, producing a delivery timeout result.
- `fail(message)`: return a failure response with the given message.

Every resolution method returns a `Promise<boolean>`. The value is `true` when this call resolved the pending prompt and `false` when another handler, manual control, or timeout already resolved it. Only the first resolution takes effect.

Handlers can be synchronous or asynchronous:

```ts
const unsubscribe = pesa.stk.onPrompt(async (prompt) => {
  if (prompt.amount > 1000) {
    await prompt.cancel();
  } else {
    await prompt.accept();
  }
});
```

### Default prompt responses

For tests that do not need conditional prompt logic, configure one default response instead of registering an `onPrompt` handler:

```ts
pesa.stk.setDefaultResponse("accept");
pesa.stk.setDefaultResponse("cancel");
pesa.stk.setDefaultResponse("timeout");
pesa.stk.setDefaultResponse("offline");
pesa.stk.setDefaultResponse({ type: "accept", pin: "4321" });
pesa.stk.setDefaultResponse({ type: "fail", message: "Declined" });
pesa.stk.setDefaultResponse(null); // Clear the default.
```

When a default response is set and no `onPrompt` handler is registered, each new prompt is answered automatically with that response. Registered `onPrompt` handlers take precedence, so the default response is not applied while an `onPrompt` handler is active. `reset()` clears the default response and unsubscribes registered handlers so scenarios do not leak between tests.

A handler can also leave the prompt pending and resolve it later, or another client can resolve it. Use manual controls when a test needs to inspect pending prompts before responding:

```ts
const [prompt] = await pesa.stk.pending();

await pesa.stk.accept(prompt.checkoutId); // Uses the user's configured PIN.
await pesa.stk.cancel(prompt.checkoutId);
await pesa.stk.timeout(prompt.checkoutId);
await pesa.stk.offline(prompt.checkoutId);
await pesa.stk.fail(prompt.checkoutId, "Declined");
```

`pesa.stk.pending()` returns prompt objects with the same fields and methods as handler prompts. The manual methods accept a `checkoutId`; `accept(checkoutId, pin?)` also accepts an optional PIN. If no response is provided, the runtime resolves the prompt when its prompt timeout expires.

`pesa.events.on(...)` provides lower-level access to pushed runtime events, including `stk_push` and `stk_push_resolved`.

## Recommended practices

### Let the ledger produce real failures

Prefer creating runtime state that naturally produces the failure instead of manually returning a failure from a prompt handler. The ledger validates the user's balance and transaction costs. A user with exactly 1000 KES may still fail to pay 1000 KES because the transaction fee is also deducted. To test insufficient funds, create a user whose balance cannot cover the amount plus the fee, then accept the prompt and assert the resulting failure callback or absence of a completed transaction:

```ts
const user = await pesa.createUser({
  name: "Low Balance",
  phone: "254700000200",
  balance: 90,
  pin: "1234",
});

pesa.stk.setDefaultResponse("accept");
// Sending an STK push for 100 KES lets the engine reject the balance check.
```

Avoid using `prompt.fail("Insufficient funds")` for this case because it bypasses balance and fee validation. Use prompt outcomes according to what you are simulating:

- `cancel()` for the user cancelling the prompt.
- `timeout()` for no user response.
- `offline()` for an unreachable phone.
- `fail(message)` for an upstream or system failure response.
- `accept("wrong-pin")` to test PIN validation failure.

### Prefer default responses for simple flows

Use `pesa.stk.setDefaultResponse(...)` when every prompt should behave the same way. Register `pesa.stk.onPrompt(...)` only when the response depends on prompt details or test state. Replace or clear the default with `setDefaultResponse(null)` when switching behavior, and call `reset()` between tests so previous defaults and handlers do not leak.

### Wait for outcomes instead of sleeping

Use `pesa.transactions.waitFor(...)`, `pesa.events.on(...)`, and `pesa.waitForIdle()` to observe asynchronous work. Assertions based on fixed sleeps can be flaky when callbacks or delayed transactions are involved.

### Drain work before resetting

`reset()` does not cancel pending prompts or background work. Resolve outstanding prompts and call `await pesa.waitForIdle()` before resetting when a test may leave work running. This prevents old callbacks or transactions from arriving during the next test.

## Idle waits

`pesa.waitForIdle()` waits for in-flight actions, background API jobs, pending STK and B2B Express prompts, transaction jobs, and callback dispatch to settle. It rejects with a timeout error if the runtime is not idle before `timeoutMs` expires.
