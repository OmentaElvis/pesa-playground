import { spawnSync } from "node:child_process";

const version = process.argv[2];
if (!version) {
  console.error("Usage: node scripts/verify-npm-packages.mjs <version>");
  process.exit(1);
}

const packageNames = [
  "@pesa-playground/test-runtime-darwin-arm64",
  "@pesa-playground/test-runtime-darwin-x64",
  "@pesa-playground/test-runtime-linux-arm64",
  "@pesa-playground/test-runtime-linux-x64",
  "@pesa-playground/test-runtime-win32-x64",
  "@pesa-playground/test",
];

function runNpm(args) {
  return spawnSync("npm", args, { encoding: "utf8" });
}

for (const packageName of packageNames) {
  const result = runNpm(["view", `${packageName}@${version}`, "version", "--json"]);
  if (result.status !== 0) {
    console.error(`Missing published package ${packageName}@${version}`);
    process.exit(1);
  }
  const parsed = JSON.parse(result.stdout.trim());
  if (parsed !== version) {
    console.error(`Unexpected version for ${packageName}: ${result.stdout.trim()}`);
    process.exit(1);
  }

  const attestation = runNpm([
    "view",
    `${packageName}@${version}`,
    "dist.attestations",
    "--json",
  ]);
  if (
    attestation.status !== 0 ||
    !attestation.stdout.trim() ||
    attestation.stdout.trim() === "null" ||
    attestation.stdout.trim() === "{}"
  ) {
    console.error(`Missing provenance attestation for ${packageName}@${version}`);
    process.exit(1);
  }
  console.log(`Verified ${packageName}@${version}`);
}

const mainManifest = runNpm([
  "view",
  `@pesa-playground/test@${version}`,
  "optionalDependencies",
  "--json",
]);
if (mainManifest.status !== 0) {
  console.error("Could not read main package optionalDependencies");
  process.exit(1);
}
const optionalDependencies = JSON.parse(mainManifest.stdout.trim());
for (const packageName of packageNames.slice(0, 5)) {
  if (optionalDependencies?.[packageName] !== version) {
    console.error(
      `Expected optional dependency ${packageName}@${version}, got ${optionalDependencies?.[packageName]}`,
    );
    process.exit(1);
  }
}

console.log(`All npm packages verified for version ${version}`);
