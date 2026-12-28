import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import http from "node:http";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";

import { PesaControlError, startPesa } from "../dist/index.js";

const defaultBinary = fileURLToPath(
  new URL(
    `../../../target/debug/pesa-test-runtime${process.platform === "win32" ? ".exe" : ""}`,
    import.meta.url,
  ),
);
const runtimeBinary = process.env.PESA_BIN ?? defaultBinary;

if (!existsSync(runtimeBinary)) {
  throw new Error(
    `Runtime binary not found at ${runtimeBinary}. Build it with ` +
      "`cargo build -p pesa-cli --no-default-features --features test-runtime --bin pesa-test-runtime` " +
      "or set PESA_BIN.",
  );
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitForValue(check, { timeoutMs = 10_000, intervalMs = 50 } = {}) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await check();
    if (value) {
      return value;
    }
    await sleep(intervalMs);
  }
  throw new Error(`Timed out after ${timeoutMs}ms waiting for condition`);
}

async function startCallbackServer() {
  const requests = [];
  const server = http.createServer((request, response) => {
    let body = "";
    request.setEncoding("utf8");
    request.on("data", (chunk) => {
      body += chunk;
    });
    request.on("end", () => {
      let parsedBody = body;
      try {
        parsedBody = JSON.parse(body);
      } catch {
        // Keep string body for non-JSON requests.
      }
      requests.push({ method: request.method, url: request.url, body, json: parsedBody });
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ ResultCode: "0", ResultDesc: "Accepted" }));
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const address = server.address();
  const baseUrl = `http://127.0.0.1:${address.port}`;
  return {
    baseUrl,
    url: `${baseUrl}/callback`,
    requests,
    close: () => new Promise((resolve) => server.close(resolve)),
  };
}

async function sendStkPush({ sandboxUrl, credentials, phone, amount, callbackUrl }) {
  const basic = Buffer.from(
    `${credentials.consumerKey}:${credentials.consumerSecret}`,
  ).toString("base64");
  const tokenResponse = await fetch(
    `${sandboxUrl}/oauth/v1/generate?grant_type=client_credentials`,
    {
      headers: { Authorization: `Basic ${basic}` },
    },
  );
  assert.equal(tokenResponse.status, 200);
  const tokenBody = await tokenResponse.json();
  const timestamp = new Date().toISOString().replace(/[-:TZ.]/g, "").slice(0, 14);
  const password = Buffer.from(
    `${credentials.shortCode}${credentials.passkey}${timestamp}`,
  ).toString("base64");
  const response = await fetch(`${sandboxUrl}/mpesa/stkpush/v1/processrequest`, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${tokenBody.access_token}`,
      "content-type": "application/json",
    },
    body: JSON.stringify({
      BusinessShortCode: credentials.shortCode,
      Password: password,
      Timestamp: timestamp,
      TransactionType: "CustomerPayBillOnline",
      Amount: String(amount),
      PartyA: phone,
      PartyB: credentials.shortCode,
      PhoneNumber: phone,
      CallBackURL: callbackUrl,
      AccountReference: "TEST-REF",
      TransactionDesc: "Smoke test",
    }),
  });
  return { status: response.status, body: await response.json() };
}

async function sendB2bExpressRequest({ sandboxUrl, credentials, request }) {
  const basic = Buffer.from(
    `${credentials.consumerKey}:${credentials.consumerSecret}`,
  ).toString("base64");
  const tokenResponse = await fetch(
    `${sandboxUrl}/oauth/v1/generate?grant_type=client_credentials`,
    {
      headers: { Authorization: `Basic ${basic}` },
    },
  );
  assert.equal(tokenResponse.status, 200);
  const tokenBody = await tokenResponse.json();
  const response = await fetch(`${sandboxUrl}/v1/ussdpush/get-msisdn`, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${tokenBody.access_token}`,
      "content-type": "application/json",
    },
    body: JSON.stringify(request),
  });
  const text = await response.text();
  let body = text;
  if (text.length > 0) {
    try {
      body = JSON.parse(text);
    } catch {
      // Keep the text body when it is not JSON.
    }
  }
  return { status: response.status, body };
}

describe("Pesa Playground test client", () => {
  test("auto-provisions the sandbox and exposes generated and native helpers", async () => {
    const pesa = await startPesa({ pesaBin: runtimeBinary });
    try {
      assert.match(pesa.url, /^http:\/\/127\.0\.0\.1:\d+$/);
      assert.ok(pesa.credentials.consumerKey);
      assert.ok(pesa.credentials.consumerSecret);
      assert.ok(pesa.credentials.passkey);
      assert.equal(pesa.credentials.shortCode, "600000");
      assert.equal(pesa.business.shortCode, "600000");

      const health = await pesa.health();
      assert.equal(health.status, "ok");
      assert.equal(health.runtime_kind, "test-runtime");

      let createdEvent;
      const userCreated = new Promise((resolve) => {
        const off = pesa.events.on("user_created", (event) => {
          createdEvent = event;
          off();
          resolve(event);
        });
      });
      const user = await pesa.createUser({
        name: "Alice",
        phone: "254700000101",
        balance: 500,
        pin: "1234",
      });
      await userCreated;
      assert.equal(createdEvent.payload.phone, user.phone);

      assert.equal(user.name, "Alice");
      assert.equal(user.balance, 500);
      const fetched = await pesa.users.get(user.id);
      assert.equal(fetched?.phone, user.phone);
      const found = await pesa.getUserByPhone(user.phone);
      assert.equal(found?.phone, user.phone);
      const listed = await pesa.getUsers();
      assert.equal(listed.length, 1);
      const typed = await pesa.call("get_user", { userId: user.id });
      assert.equal(typed?.phone, user.phone);

      const business = await pesa.createBusiness({
        name: "Second Business",
        shortCode: "600222",
        workingBalance: 200,
        utilityBalance: 20,
        till: 600333,
      });
      assert.equal(business.shortCode, "600222");
      assert.equal(business.workingBalance, 200);
      assert.equal(business.till?.tillNumber, 600333);
    } finally {
      await pesa.stop();
    }
  });

  test("pushes STK prompt events to Node and settles the transaction", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({
      pesaBin: runtimeBinary,
    });
    try {
      const user = await pesa.createUser({
        name: "Bob",
        phone: "254700000102",
        balance: 500,
        pin: "4321",
      });

      const promptReceived = new Promise((resolve) => {
        pesa.stk.onPrompt(async (prompt) => {
          await prompt.accept();
          resolve(prompt);
        });
      });

      const stk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 150,
        callbackUrl: callback.url,
      });
      assert.equal(stk.status, 200);
      assert.equal(String(stk.body.ResponseCode), "0");

      const prompt = await promptReceived;
      assert.equal(prompt.amount, 150);
      assert.equal(prompt.userPhone, user.phone);
      assert.equal(prompt.businessName, "Test Business");

      const transaction = await pesa.transactions.waitFor({
        amount: 150,
        phone: user.phone,
        timeoutMs: 10_000,
      });
      assert.equal(transaction.status, "completed");
      assert.equal(transaction.amount, 150);

      await waitForValue(() => callback.requests.length > 0);
      const events = await pesa.events.since(0);
      const names = events.events.map((event) => event.event);
      assert.ok(names.includes("stk_push"));
      assert.ok(names.includes("stk_push_resolved"));
      assert.ok(names.includes("new_transaction"));
    } finally {
      await pesa.stop();
      await callback.close();
    }
  });

  test("supports manual STK controls and reset", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({
      pesaBin: runtimeBinary,
    });
    try {
      const user = await pesa.createUser({
        name: "Carol",
        phone: "254700000103",
        balance: 500,
        pin: "4321",
      });
      const stk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 90,
        callbackUrl: callback.url,
      });
      assert.equal(stk.status, 200);

      const pendingPrompt = await waitForValue(async () => {
        const pending = await pesa.stk.pending();
        return pending[0];
      });
      assert.equal(pendingPrompt.amount, 90);
      assert.equal(pendingPrompt.userPhone, user.phone);

      const resolved = await pesa.stk.fail(pendingPrompt.checkoutId, "Declined");
      assert.equal(resolved, true);
      await waitForValue(async () => (await pesa.stk.pending()).length === 0);

      const acceptedStk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 40,
        callbackUrl: callback.url,
      });
      assert.equal(acceptedStk.status, 200);
      const acceptedPrompt = await waitForValue(async () => {
        const pending = await pesa.stk.pending();
        return pending.find((entry) => entry.amount === 40);
      });
      assert.equal(await pesa.stk.accept(acceptedPrompt.checkoutId), true);
      const acceptedTransaction = await pesa.transactions.waitFor({
        amount: 40,
        phone: user.phone,
        timeoutMs: 10_000,
      });
      assert.equal(acceptedTransaction.status, "completed");

      await pesa.waitForIdle({ timeoutMs: 5_000 });
      await pesa.reset();
      assert.equal((await pesa.users.list()).length, 0);
      assert.equal(pesa.credentials.shortCode, "600000");
      assert.match(pesa.url, /^http:\/\/127\.0\.0\.1:\d+$/);
    } finally {
      await pesa.stop();
      await callback.close();
    }
  });

  test("waits for background work and reports idle snapshots", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({
      pesaBin: runtimeBinary,
    });
    try {
      const initial = await pesa.idle();
      assert.equal(initial.idle, true);
      assert.equal(initial.pendingActions, 0);
      assert.equal(initial.activeJobs, 0);
      assert.equal(initial.pendingStkPrompts, 0);
      assert.equal(initial.pendingTransactionJobs, 0);

      const user = await pesa.createUser({
        name: "Dina",
        phone: "254700000105",
        balance: 500,
        pin: "1234",
      });
      const stk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 75,
        callbackUrl: callback.url,
      });
      assert.equal(stk.status, 200);

      const pendingPrompt = await waitForValue(async () => {
        const pending = await pesa.stk.pending();
        return pending[0];
      });
      assert.equal(pendingPrompt.amount, 75);

      const busy = await pesa.idle();
      assert.equal(busy.idle, false);
      assert.ok(busy.pendingStkPrompts >= 1);
      assert.ok(busy.activeJobs >= 1);

      await assert.rejects(
        () => pesa.waitForIdle({ timeoutMs: 100, pollMs: 10 }),
        (error) => error instanceof PesaControlError && error.kind === "timeout",
      );

      assert.equal(await pendingPrompt.accept(), true);
      const settled = await pesa.waitForIdle({ timeoutMs: 5_000, pollMs: 10 });
      assert.equal(settled.idle, true);
      assert.equal(settled.pendingActions, 0);
      assert.equal(settled.activeJobs, 0);
      assert.equal(settled.pendingStkPrompts, 0);
      assert.equal(settled.pendingTransactionJobs, 0);
      assert.ok(callback.requests.length > 0);
      const transaction = await pesa.transactions.waitFor({
        amount: 75,
        phone: user.phone,
        timeoutMs: 1_000,
      });
      assert.equal(transaction.status, "completed");
    } finally {
      await pesa.stop();
      await callback.close();
    }
  });

  test("supports default STK responses and clears them on reset", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({
      pesaBin: runtimeBinary,
    });
    try {
      const user = await pesa.createUser({
        name: "Frank",
        phone: "254700000108",
        balance: 500,
        pin: "4321",
      });

      pesa.stk.setDefaultResponse("accept");
      let stk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 55,
        callbackUrl: callback.url,
      });
      assert.equal(stk.status, 200);
      const accepted = await pesa.transactions.waitFor({
        amount: 55,
        phone: user.phone,
        timeoutMs: 10_000,
      });
      assert.equal(accepted.status, "completed");

      pesa.stk.setDefaultResponse({ type: "fail", message: "Declined by user" });
      const callbackCount = callback.requests.length;
      stk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 60,
        callbackUrl: callback.url,
      });
      assert.equal(stk.status, 200);
      await pesa.waitForIdle({ timeoutMs: 5_000 });
      await waitForValue(() => callback.requests.length > callbackCount);
      assert.ok(!(await pesa.transactions.recent(50)).some((entry) => entry.amount === 60));

      let handlerCalled = false;
      const unsubscribe = pesa.stk.onPrompt(async (prompt) => {
        handlerCalled = true;
        await prompt.accept();
      });
      stk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 65,
        callbackUrl: callback.url,
      });
      assert.equal(stk.status, 200);
      const handled = await pesa.transactions.waitFor({
        amount: 65,
        phone: user.phone,
        timeoutMs: 10_000,
      });
      assert.equal(handled.status, "completed");
      assert.equal(handlerCalled, true);
      unsubscribe();

      pesa.stk.setDefaultResponse("timeout");
      const leftover = pesa.stk.onPrompt(() => {});
      await pesa.waitForIdle({ timeoutMs: 5_000 });
      await pesa.reset();
      leftover();

      const freshUser = await pesa.createUser({
        name: "Grace",
        phone: "254700000109",
        balance: 500,
        pin: "1234",
      });
      stk = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: freshUser.phone,
        amount: 70,
        callbackUrl: callback.url,
      });
      assert.equal(stk.status, 200);
      const pending = await waitForValue(async () => {
        const prompts = await pesa.stk.pending();
        return prompts.find((entry) => entry.amount === 70);
      });
      await sleep(100);
      assert.ok(
        (await pesa.stk.pending()).some((entry) => entry.checkoutId === pending.checkoutId),
      );
      assert.equal(await pesa.stk.fail(pending.checkoutId, "Cleanup"), true);
      await pesa.waitForIdle({ timeoutMs: 5_000 });
    } finally {
      await pesa.stop();
      await callback.close();
    }
  });

  test("reuses a runtime across lifecycle callbacks and resets state", async () => {
    const pesa = await startPesa({ pesaBin: runtimeBinary });
    try {
      await pesa.createUser({
        name: "Eve",
        phone: "254700000106",
        balance: 200,
        pin: "1234",
      });
      assert.equal((await pesa.users.list()).length, 1);

      await pesa.reset();
      assert.equal((await pesa.users.list()).length, 0);
      await pesa.createUser({
        name: "Reseated",
        phone: "254700000107",
        balance: 100,
        pin: "1234",
      });
      assert.equal((await pesa.users.list()).length, 1);
      assert.equal((await pesa.idle()).idle, true);
    } finally {
      await pesa.stop();
    }

    const restarted = await startPesa({ pesaBin: runtimeBinary });
    try {
      assert.equal((await restarted.users.list()).length, 0);
    } finally {
      await restarted.stop();
    }
  });

  test("applies global and project prompt settings", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({ pesaBin: runtimeBinary });
    try {
      const user = await pesa.createUser({
        name: "Settings User",
        phone: "254700000110",
        balance: 500,
        pin: "4321",
      });

      const settings = await pesa.getSettings();
      await pesa.setSettings({
        ...settings,
        stk_prompt: {
          timeout_secs: 5,
          auto_response: { accepted: { pin: "4321" } },
          auto_response_delay_secs: 0,
        },
      });

      const accepted = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 55,
        callbackUrl: callback.url,
      });
      assert.equal(accepted.status, 200);
      const transaction = await pesa.transactions.waitFor({
        amount: 55,
        phone: user.phone,
        timeoutMs: 10_000,
      });
      assert.equal(transaction.status, "completed");
      await waitForValue(() => callback.requests.length >= 1);

      const project = await pesa.getProject(pesa.bootstrap.project.id);
      await pesa.updateProject(project.id, {
        stk_prompt: {
          timeout_secs: 5,
          auto_response: "cancelled",
          auto_response_delay_secs: 0,
        },
      });
      const beforeCancel = await pesa.accounting.snapshot({ phones: [user.phone] });
      const cancelled = await sendStkPush({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        phone: user.phone,
        amount: 45,
        callbackUrl: callback.url,
      });
      assert.equal(cancelled.status, 200);
      await waitForValue(() => callback.requests.length >= 2);
      await pesa.waitForIdle({ timeoutMs: 5_000 });
      const afterCancel = await pesa.accounting.snapshot({ phones: [user.phone] });
      assert.equal(
        afterCancel.users[user.phone].balance,
        beforeCancel.users[user.phone].balance,
      );
      assert.equal((await pesa.stk.pending()).length, 0);
    } finally {
      await pesa.stop();
      await callback.close();
    }
  });

  test("resolves the runtime from explicit, env, and error paths", async () => {
    const previous = process.env.PESA_BIN;
    try {
      process.env.PESA_BIN = runtimeBinary;
      const fromEnv = await startPesa();
      try {
        assert.equal((await fromEnv.health()).runtime_kind, "test-runtime");
      } finally {
        await fromEnv.stop();
      }

      process.env.PESA_BIN = "/nonexistent/pesa-test-runtime";
      const explicit = await startPesa({ pesaBin: runtimeBinary });
      try {
        assert.equal((await explicit.health()).runtime_kind, "test-runtime");
      } finally {
        await explicit.stop();
      }

      await assert.rejects(
        () => startPesa({ pesaBin: "/nonexistent/pesa-test-runtime" }),
        /Could not find the Pesa Playground test runtime/,
      );
    } finally {
      if (previous === undefined) {
        delete process.env.PESA_BIN;
      } else {
        process.env.PESA_BIN = previous;
      }
    }
  });

  test("isolates parallel runtimes and honors sandbox port overrides", async () => {
    const [first, second] = await Promise.all([
      startPesa({ pesaBin: runtimeBinary, sandbox: { port: 0 } }),
      startPesa({ pesaBin: runtimeBinary, sandbox: { port: 0 } }),
    ]);
    try {
      await first.createUser({
        name: "First",
        phone: "254700000104",
        balance: 100,
        pin: "1234",
      });
      assert.equal((await first.users.list()).length, 1);
      assert.equal((await second.users.list()).length, 0);
      assert.notEqual(first.url, second.url);
    } finally {
      await Promise.all([first.stop(), second.stop()]);
    }
  });

  test("bootstraps from environment with fixed credentials and users", async () => {
    const baseEnv = { ...process.env };
    delete baseEnv.PESA_BOOTSTRAP;
    delete baseEnv.PESA_BOOTSTRAP_FILE;
    delete baseEnv.PESA_BOOTSTRAP_OVERRIDE;
    const pesa = await startPesa({
      pesaBin: runtimeBinary,
      env: {
        ...baseEnv,
        PESA_BUSINESS_NAME: "Env Business",
        PESA_SHORTCODE: "600321",
        PESA_CONSUMER_KEY: "fixed-consumer-key",
        PESA_CONSUMER_SECRET: "fixed-consumer-secret",
        PESA_SANDBOX_PORT: "0",
        PESA_USER_COUNT: "2",
        PESA_FIRST_USER_PHONE: "254700000801",
        PESA_USER_BALANCE: "250",
        PESA_USER_PIN: "4321",
      },
    });
    try {
      assert.equal(pesa.business.name, "Env Business");
      assert.equal(pesa.business.shortCode, "600321");
      assert.equal(pesa.credentials.shortCode, "600321");
      assert.equal(pesa.credentials.consumerKey, "fixed-consumer-key");
      assert.equal(pesa.credentials.consumerSecret, "fixed-consumer-secret");
      assert.ok(pesa.credentials.passkey);

      const users = await pesa.users.list();
      assert.equal(users.length, 2);
      assert.deepEqual(
        users.map((user) => user.phone),
        ["254700000801", "254700000802"],
      );
      assert.ok(users.every((user) => user.balance === 250 && user.pin === "4321"));

      const basic = Buffer.from(
        `${pesa.credentials.consumerKey}:${pesa.credentials.consumerSecret}`,
      ).toString("base64");
      const tokenResponse = await fetch(
        `${pesa.url}/oauth/v1/generate?grant_type=client_credentials`,
        { headers: { Authorization: `Basic ${basic}` } },
      );
      assert.equal(tokenResponse.status, 200);

      await pesa.createUser({
        name: "Extra",
        phone: "254700000899",
        balance: 10,
        pin: "1111",
      });
      assert.equal((await pesa.users.list()).length, 3);
      await pesa.reset();
      const resetUsers = await pesa.users.list();
      assert.equal(resetUsers.length, 2);
      assert.equal(pesa.credentials.consumerKey, "fixed-consumer-key");
      assert.equal(pesa.credentials.shortCode, "600321");
    } finally {
      await pesa.stop();
    }
  });

  test("sets up B2C and C2B flows with accounting checks", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({ pesaBin: runtimeBinary });
    try {
      const payoutUser = await pesa.createUser({
        name: "Payout User",
        phone: "254700001101",
        balance: 500,
        pin: "1234",
      });
      const b2c = await pesa.b2c.setup();
      assert.equal(b2c.shortCode, pesa.credentials.shortCode);
      assert.equal(b2c.operator.username, "test_operator");
      assert.ok(b2c.securityCredential.length > 0);

      const beforeB2c = await pesa.accounting.snapshot({ phones: [payoutUser.phone] });
      const response = await b2c.request({
        phone: payoutUser.phone,
        amount: 100,
        resultUrl: `${callback.baseUrl}/b2c/result`,
      });
      assert.equal(response.status, 200);
      assert.equal(String(response.body.ResponseCode), "0");
      const b2cCallback = await waitForValue(() =>
        callback.requests.find((request) => request.url === "/b2c/result"),
      );
      assert.equal(b2cCallback.json.Result.ResultCode, "0");

      const b2cTransaction = await pesa.transactions.waitFor({
        phone: payoutUser.phone,
        amount: 100,
        timeoutMs: 10_000,
      });
      await pesa.waitForIdle({ timeoutMs: 5_000 });
      const afterB2c = await pesa.accounting.snapshot({ phones: [payoutUser.phone] });
      pesa.accounting.expectDeltas(beforeB2c, afterB2c, {
        business: { utilityBalance: -100, chargesAmount: -b2cTransaction.fee },
        users: { [payoutUser.phone]: 100 },
      });

      const payer = await pesa.createUser({
        name: "C2B Payer",
        phone: "254700001102",
        balance: 500,
        pin: "1234",
      });
      const c2b = await pesa.c2b.setup({
        validationUrl: `${callback.baseUrl}/c2b/validation`,
        confirmationUrl: `${callback.baseUrl}/c2b/confirmation`,
      });
      assert.equal(c2b.accountNumber, Number(pesa.credentials.shortCode));

      const beforeC2b = await pesa.accounting.snapshot({ phones: [payer.phone] });
      await c2b.pay({
        phone: payer.phone,
        amount: 100,
        accountReference: "INV-101",
      });
      const validation = await waitForValue(() =>
        callback.requests.find((request) => request.url === "/c2b/validation"),
      );
      assert.equal(validation.json.BillRefNumber, "INV-101");
      assert.equal(validation.json.TransAmount, "100.00");
      const confirmation = await waitForValue(() =>
        callback.requests.find((request) => request.url === "/c2b/confirmation"),
      );
      assert.equal(confirmation.json.BillRefNumber, "INV-101");

      const c2bTransaction = await pesa.transactions.waitFor({
        phone: payer.phone,
        amount: 100,
        timeoutMs: 10_000,
      });
      await pesa.waitForIdle({ timeoutMs: 5_000 });
      const afterC2b = await pesa.accounting.snapshot({ phones: [payer.phone] });
      pesa.accounting.expectDeltas(beforeC2b, afterC2b, {
        business: { utilityBalance: 100 },
        users: { [payer.phone]: -(100 + c2bTransaction.fee) },
      });

      const tillRegistration = await pesa.c2b.registerUrls({
        accountType: "till",
        accountNumber: 601999,
        validationUrl: `${callback.baseUrl}/c2b/till-validation`,
        confirmationUrl: `${callback.baseUrl}/c2b/till-confirmation`,
      });
      assert.equal(tillRegistration.accountType, "till");
      assert.equal(tillRegistration.accountNumber, 601999);
      assert.equal(tillRegistration.response.ResponseCode, "0");

      // The helper server above is only a local test fixture for direct sandbox API
      // checks. External app tests should route callbacks to the application itself.
      assert.ok(callback.requests.length >= 3);
    } finally {
      await pesa.stop();
      await callback.close();
    }
  });

  test("sets up B2B payment requests with accounting checks", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({ pesaBin: runtimeBinary });
    try {
      const supplier = await pesa.createBusiness({
        name: "Supplier Business",
        shortCode: "600888",
        workingBalance: 0,
        utilityBalance: 0,
      });
      const b2b = await pesa.b2b.setup();
      assert.equal(b2b.shortCode, pesa.credentials.shortCode);
      assert.equal(b2b.operator.username, "test_b2b_operator");
      assert.ok(b2b.securityCredential.length > 0);

      const beforeSender = await pesa.accounting.snapshot();
      const beforeSupplier = await pesa.accounting.snapshot({ businessId: supplier.id });
      const response = await b2b.request({
        commandId: "BusinessPayBill",
        partyB: supplier.shortCode,
        amount: 250,
        accountReference: "INV-B2B",
        requester: "254700001000",
        occassion: "Supplier invoice",
        resultUrl: `${callback.baseUrl}/b2b/result`,
      });
      assert.equal(response.status, 200);
      assert.equal(String(response.body.ResponseCode), "0");

      const b2bCallback = await waitForValue(() =>
        callback.requests.find((request) => request.url === "/b2b/result"),
      );
      assert.equal(b2bCallback.json.Result.ResultCode, "0");
      assert.equal(
        b2bCallback.json.Result.ReferenceData.ReferenceItem[0].Value,
        "INV-B2B",
      );

      const transaction = await pesa.transactions.waitFor({
        amount: 250,
        transactionType: "b2b_payment",
        timeoutMs: 10_000,
      });
      await pesa.waitForIdle({ timeoutMs: 5_000 });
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
      await callback.close();
    }
  });

  test("handles B2B Express Checkout prompts and default responses", async () => {
    const callback = await startCallbackServer();
    const pesa = await startPesa({ pesaBin: runtimeBinary });
    try {
      const merchant = await pesa.createBusiness({
        name: "Paying Merchant",
        shortCode: "600881",
        workingBalance: 500,
        till: { number: 600882 },
      });
      const vendor = await pesa.createBusiness({
        name: "Vendor Business",
        shortCode: "600883",
        utilityBalance: 0,
      });

      const promptReceived = new Promise((resolve) => {
        const unsubscribe = pesa.b2b.express.onPrompt(async (prompt) => {
          unsubscribe();
          await prompt.accept();
          resolve(prompt);
        });
      });

      const beforeMerchant = await pesa.accounting.snapshot({ businessId: merchant.id });
      const response = await sendB2bExpressRequest({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        request: {
          primaryShortCode: String(merchant.till.tillNumber),
          receiverShortCode: vendor.shortCode,
          amount: "125.00",
          paymentRef: "INV-EXPRESS-001",
          callbackUrl: `${callback.baseUrl}/b2b-express/result`,
          partnerName: "Vendor Supplies",
          RequestRefID: "express-node-success",
        },
      });
      assert.equal(response.status, 200);
      assert.deepEqual(response.body, {
        code: "0",
        status: "USSD Initiated Successfully",
      });

      const prompt = await promptReceived;
      assert.equal(prompt.requestRefId, "express-node-success");
      assert.equal(prompt.merchantTillNumber, "600882");
      assert.equal(prompt.vendorPaybillNumber, "600883");
      assert.equal(prompt.amount, 125);

      const successCallback = await waitForValue(() =>
        callback.requests.find((request) => request.url === "/b2b-express/result"),
      );
      assert.equal(successCallback.json.resultCode, "0");
      assert.equal(successCallback.json.requestId, "express-node-success");
      assert.equal(successCallback.json.status, "SUCCESS");
      const transaction = await pesa.transactions.waitFor({
        amount: 125,
        transactionType: "b2b_express_checkout",
        timeoutMs: 10_000,
      });
      await pesa.waitForIdle({ timeoutMs: 5_000 });
      const afterMerchant = await pesa.accounting.snapshot({ businessId: merchant.id });
      pesa.accounting.expectDeltas(beforeMerchant, afterMerchant, {
        business: {
          workingBalance: -125,
          chargesAmount: -transaction.fee,
        },
      });

      pesa.b2b.express.setDefaultResponse("cancel");
      const cancelledResponse = await sendB2bExpressRequest({
        sandboxUrl: pesa.url,
        credentials: pesa.credentials,
        request: {
          primaryShortCode: String(merchant.till.tillNumber),
          receiverShortCode: vendor.shortCode,
          amount: "10.00",
          paymentRef: "INV-EXPRESS-002",
          callbackUrl: `${callback.baseUrl}/b2b-express/cancelled`,
          partnerName: "Vendor Supplies",
          RequestRefID: "express-node-cancel",
        },
      });
      assert.equal(cancelledResponse.status, 200);
      const cancelCallback = await waitForValue(() =>
        callback.requests.find((request) => request.url === "/b2b-express/cancelled"),
      );
      assert.equal(cancelCallback.json.resultCode, "4001");
      assert.equal(cancelCallback.json.resultDesc, "User cancelled transaction");
    } finally {
      await pesa.stop();
      await callback.close();
    }
  });

  test("exposes the generated KRA business helper", async () => {
    const pesa = await startPesa({ pesaBin: runtimeBinary });
    try {
      const kra = await pesa.b2b.kra();
      assert.equal(kra.shortCode, "572572");
      assert.equal(kra.name, "Kenya Revenue Authority");
      const snapshot = await pesa.accounting.snapshot({ businessId: kra.id });
      assert.equal(snapshot.business.shortCode, "572572");
    } finally {
      await pesa.stop();
    }
  });

  test("programmatic options override bootstrap environment", async () => {
    const baseEnv = { ...process.env };
    delete baseEnv.PESA_BOOTSTRAP;
    delete baseEnv.PESA_BOOTSTRAP_FILE;
    delete baseEnv.PESA_BOOTSTRAP_OVERRIDE;
    const pesa = await startPesa({
      pesaBin: runtimeBinary,
      env: {
        ...baseEnv,
        PESA_SHORTCODE: "600321",
        PESA_PROJECT_NAME: "Env Project",
        PESA_USER_COUNT: "3",
      },
      business: { name: "Option Business", shortCode: "600654" },
      project: { name: "Option Project" },
      credentials: { consumerKey: "option-key", consumerSecret: "option-secret", passkey: "option-pass" },
      users: {
        explicit: [{ name: "Option User", phone: "254700000901", balance: 40, pin: "8765" }],
      },
    });
    try {
      assert.equal(pesa.business.name, "Option Business");
      assert.equal(pesa.business.shortCode, "600654");
      assert.equal(pesa.credentials.consumerKey, "option-key");
      assert.equal(pesa.credentials.consumerSecret, "option-secret");
      assert.equal(pesa.credentials.passkey, "option-pass");
      assert.equal(pesa.credentials.shortCode, "600654");
      assert.equal(pesa.bootstrap.project.name, "Option Project");
      const users = await pesa.users.list();
      assert.equal(users.length, 1);
      assert.equal(users[0].phone, "254700000901");
      assert.equal(users[0].pin, "8765");
    } finally {
      await pesa.stop();
    }
  });
});
