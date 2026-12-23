# Pesa Playground Test Client

Node/TypeScript test helpers for running Pesa Playground alongside Vitest, Playwright, or other Node test runners.

## Usage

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
      await prompt.accept("1234");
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

- `startPesa(options)` starts an isolated runtime and returns a configured sandbox.
- `pesa.url`: sandbox HTTP base URL.
- `pesa.credentials`: `{ consumerKey, consumerSecret, passkey, shortCode, tillNumber? }`.
- `pesa.business`: the default provisioned business.
- `pesa.createBusiness({ name, shortCode, workingBalance, utilityBalance, till })`
- `pesa.createUser({ name, phone, balance, pin })`
- `pesa.users`: `create`, `list`, `get`, `findByPhone`
- `pesa.transactions`: `recent`, `get`, `waitFor`
- `pesa.stk`: `pending`, `accept`, `cancel`, `timeout`, `offline`, `fail`, `onPrompt`
- `pesa.events`: `on`, `since`
- `pesa.reset()`: reset runtime state and provision the default environment again.
- `pesa.stop()`: stop the runtime process.

The full contract is exposed directly as typed methods on `pesa` as well, for
example `pesa.getUsers()`, `pesa.getProjects()`, and `pesa.transfer(...)`.
Contract actions that have cleaner convenience wrappers above (`createBusiness`,
`createUser`, `createProject`, `startSandbox`, and `stopSandbox`) keep the
high-level signatures; use `pesa.call("create_business", ...)` for the raw
contract form of those actions.

The runtime client and action/event types are generated from the shared
Pesa Playground contract. `pesa.call` is typed against the same action and
result maps, and the generated contract is also available from
`@pesa-playground/test/contract`.

Additional runtime access is available directly on `pesa` when needed: `call`, `health`, `startSandbox`, `stopSandbox`, and `createProject`.

```ts
const health = await pesa.health();
const projects = await pesa.call("get_projects", {});
```

## Options

`startPesa` accepts:

- `sandbox`: `{ host?, port? }` for the sandbox HTTP server.
- `business`: defaults for the auto-provisioned business.
- `project`: defaults for the auto-provisioned project.
- `pesaBin`: path to the Pesa Playground test runtime binary. Development override for `PESA_BIN`. Otherwise the matching `@pesa-playground/test-runtime-*` platform package is resolved.
- `env`: environment passed to the runtime process.
- `readyTimeoutMs`: startup readiness timeout.
