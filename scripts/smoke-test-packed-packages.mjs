import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, cpSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [wrapperArg, platformArg] = process.argv.slice(2);
if (!wrapperArg || !platformArg) {
  console.error(
    "Usage: node scripts/smoke-test-packed-packages.mjs <wrapper-tarball-dir> <platform-tarball-dir>",
  );
  process.exit(1);
}

const smokeScript = fileURLToPath(new URL("./smoke-test-installed-packages.mjs", import.meta.url));

function tarballsIn(directory) {
  return readdirSync(resolve(directory))
    .filter((entry) => entry.endsWith(".tgz"))
    .map((entry) => join(resolve(directory), entry));
}

const wrapperTarballs = tarballsIn(wrapperArg);
const platformTarballs = tarballsIn(platformArg);
if (wrapperTarballs.length !== 1) {
  console.error(`Expected one wrapper tarball in ${wrapperArg}, found ${wrapperTarballs.length}`);
  process.exit(1);
}
if (platformTarballs.length !== 1) {
  console.error(`Expected one platform tarball in ${platformArg}, found ${platformTarballs.length}`);
  process.exit(1);
}

const temp = mkdtempSync(join(tmpdir(), "pesa-packed-smoke-"));
try {
  writeFileSync(
    join(temp, "package.json"),
    JSON.stringify({ name: "pesa-packed-smoke", private: true, type: "module" }, null, 2),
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
      "--omit=peer",
      ...wrapperTarballs,
      ...platformTarballs,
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
