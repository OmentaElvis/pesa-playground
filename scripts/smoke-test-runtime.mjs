import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { resolve } from "node:path";

const binaryArg = process.argv[2];
if (!binaryArg) {
  console.error("Usage: node scripts/smoke-test-runtime.mjs <path-to-pesa-test-runtime>");
  process.exit(1);
}

const binary = resolve(binaryArg);
if (!existsSync(binary)) {
  console.error(`Runtime binary not found: ${binary}`);
  process.exit(1);
}

const FRAME_PREFIX = "@@PPG@@ ";
const TIMEOUT_MS = 30_000;
const child = spawn(binary, [], { stdio: ["pipe", "pipe", "pipe"] });

let stdoutBuffer = "";
let stderrText = "";
let nextId = 1;
let closed = false;
const pending = new Map();

const ready = new Promise((resolveReady, rejectReady) => {
  const timer = setTimeout(() => {
    rejectReady(new Error(`Timed out waiting for runtime readiness${stderrText ? `: ${stderrText.trim()}` : ""}`));
  }, TIMEOUT_MS);

  const failPending = (error) => {
    for (const entry of pending.values()) {
      entry.reject(error);
    }
    pending.clear();
  };

  const onExit = (code, signal) => {
    closed = true;
    clearTimeout(timer);
    const error = new Error(
      `Runtime exited before completion (code=${code ?? "null"}, signal=${signal ?? "null"})${stderrText ? `: ${stderrText.trim()}` : ""}`,
    );
    rejectReady(error);
    failPending(error);
  };

  child.once("error", (error) => {
    closed = true;
    clearTimeout(timer);
    const wrapped = new Error(`Failed to start runtime: ${error.message}`);
    rejectReady(wrapped);
    failPending(wrapped);
  });
  child.once("exit", onExit);
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk) => {
    stderrText += chunk;
    if (stderrText.length > 16_000) {
      stderrText = stderrText.slice(-16_000);
    }
  });

  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk) => {
    stdoutBuffer += chunk;
    let newline = stdoutBuffer.indexOf("\n");
    while (newline >= 0) {
      const line = stdoutBuffer.slice(0, newline).trim();
      stdoutBuffer = stdoutBuffer.slice(newline + 1);
      newline = stdoutBuffer.indexOf("\n");
      if (!line.startsWith(FRAME_PREFIX)) {
        continue;
      }

      let frame;
      try {
        frame = JSON.parse(line.slice(FRAME_PREFIX.length));
      } catch {
        failPending(new Error(`Invalid runtime protocol frame: ${line}`));
        continue;
      }

      if (frame.type === "ready") {
        clearTimeout(timer);
        resolveReady(frame);
        continue;
      }
      if (frame.type === "response") {
        const entry = pending.get(frame.id);
        if (entry) {
          pending.delete(frame.id);
          entry.resolve(frame.result);
        }
        continue;
      }
      if (frame.type === "error") {
        const error = new Error(
          frame.error?.message ?? "Runtime protocol request failed",
        );
        if (frame.id === null || frame.id === undefined) {
          rejectReady(error);
          continue;
        }
        const entry = pending.get(frame.id);
        if (entry) {
          pending.delete(frame.id);
          entry.reject(error);
        }
      }
    }
  });
});

const request = (method, fields = {}) => {
  if (closed) {
    return Promise.reject(new Error("Runtime is closed"));
  }
  const id = nextId;
  nextId += 1;
  return new Promise((resolveRequest, rejectRequest) => {
    pending.set(id, { resolve: resolveRequest, reject: rejectRequest });
    child.stdin.write(`${JSON.stringify({ id, method, ...fields })}\n`, (error) => {
      if (error) {
        pending.delete(id);
        rejectRequest(error);
      }
    });
  });
};

try {
  const readyFrame = await ready;
  if (readyFrame.protocol !== 1) {
    throw new Error(`Unexpected runtime protocol version: ${readyFrame.protocol}`);
  }

  const health = await request("health");
  if (health?.status !== "ok" || health?.runtime_kind !== "test-runtime") {
    throw new Error(`Unexpected health response: ${JSON.stringify(health)}`);
  }

  const user = await request("action", {
    action: "create_user",
    params: {
      name: "Smoke User",
      phone: "254700000001",
      balance: 100,
      pin: "1234",
    },
  });
  if (user?.phone !== "254700000001") {
    throw new Error(`Unexpected create_user response: ${JSON.stringify(user)}`);
  }

  await request("shutdown");
  child.stdin.end();
  const exitCode = await new Promise((resolveExit, rejectExit) => {
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      rejectExit(new Error("Timed out waiting for runtime shutdown"));
    }, 10_000);
    child.once("exit", (code) => {
      clearTimeout(timer);
      resolveExit(code);
    });
  });
  if (exitCode !== 0) {
    throw new Error(`Runtime exited with code ${exitCode}`);
  }

  console.log(`runtime smoke ok: ${binary}`);
} catch (error) {
  child.kill("SIGKILL");
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
}
