import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import http from "node:http";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";

import { startPesa } from "../dist/index.js";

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
      requests.push({ method: request.method, url: request.url, body });
      response.writeHead(200, { "content-type": "application/json" });
      response.end("{}");
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const address = server.address();
  return {
    url: `http://127.0.0.1:${address.port}/callback`,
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
      project: { callbackUrl: callback.url },
    });
    try {
      const user = await pesa.createUser({
        name: "Bob",
        phone: "254700000102",
        balance: 500,
        pin: "1234",
      });

      const promptReceived = new Promise((resolve) => {
        pesa.stk.onPrompt(async (prompt) => {
          await prompt.accept("1234");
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
      project: { callbackUrl: callback.url },
    });
    try {
      const user = await pesa.createUser({
        name: "Carol",
        phone: "254700000103",
        balance: 500,
        pin: "1234",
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

      await pesa.reset();
      assert.equal((await pesa.users.list()).length, 0);
      assert.equal(pesa.credentials.shortCode, "600000");
      assert.match(pesa.url, /^http:\/\/127\.0\.0\.1:\d+$/);
    } finally {
      await pesa.stop();
      await callback.close();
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
});
