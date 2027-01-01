import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const version = process.argv[2];
if (!version) {
  console.error("Usage: node scripts/smoke-test-from-registry.mjs <version>");
  process.exit(1);
}

const smokeScript = fileURLToPath(new URL("./smoke-test-installed-packages.mjs", import.meta.url));
const temp = mkdtempSync(join(tmpdir(), "pesa-registry-smoke-"));
try {
  writeFileSync(
    join(temp, "package.json"),
    JSON.stringify({ name: "pesa-registry-smoke", private: true, type: "module" }, null, 2),
  );
  cpSync(smokeScript, join(temp, "smoke-test-installed-packages.mjs"));

  const install = spawnSync(
    "npm",
    [
      "install",
      "--ignore-scripts",
      "--no-audit",
      "--no-fund",
      "--no-package-lock",
      `@pesa-playground/test@${version}`,
    ],
    { cwd: temp, stdio: "inherit", shell: process.platform === "win32" },
  );
  if (install.error) {
    console.error(install.error.message);
    process.exit(1);
  }
  if (install.status !== 0) {
    process.exit(install.status ?? 1);
  }

  const smoke = spawnSync(process.execPath, ["smoke-test-installed-packages.mjs"], {
    cwd: temp,
    stdio: "inherit",
  });
  process.exit(smoke.status ?? 1);
} finally {
  rmSync(temp, { recursive: true, force: true });
}
