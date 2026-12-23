import { spawnSync } from "node:child_process";
import { readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

const directoryArg = process.argv[2];
if (!directoryArg) {
  console.error("Usage: node scripts/stage-npm-packages.mjs <tarball-directory>");
  process.exit(1);
}

const directory = resolve(directoryArg);

function findTarballs(path) {
  const tarballs = [];
  for (const entry of readdirSync(path)) {
    const fullPath = join(path, entry);
    if (statSync(fullPath).isDirectory()) {
      tarballs.push(...findTarballs(fullPath));
    } else if (entry.endsWith(".tgz")) {
      tarballs.push(fullPath);
    }
  }
  return tarballs.sort();
}

function packageManifest(tarball) {
  const result = spawnSync("tar", ["-xOf", tarball, "package/package.json"], {
    encoding: "utf8",
  });
  if (result.status !== 0) {
    throw new Error(`Could not read package.json from ${tarball}`);
  }
  const manifest = JSON.parse(result.stdout);
  if (!manifest.name || !manifest.version) {
    throw new Error(`Tarball is missing name or version: ${tarball}`);
  }
  return manifest;
}

function runNpm(args, options = {}) {
  return spawnSync("npm", args, {
    encoding: "utf8",
    ...options,
  });
}

function isPublished(name, version) {
  const result = runNpm(["view", `${name}@${version}`, "version", "--json"]);
  if (result.status !== 0) {
    return false;
  }
  return result.stdout.trim() === JSON.stringify(version) || result.stdout.trim() === version;
}

function collectStaged(node, output) {
  if (!node) {
    return;
  }
  if (Array.isArray(node)) {
    for (const item of node) {
      collectStaged(item, output);
    }
    return;
  }
  if (typeof node !== "object") {
    return;
  }
  if (typeof node.name === "string" && typeof node.version === "string") {
    output.add(`${node.name}@${node.version}`);
  }
  if (typeof node.package === "string" && typeof node.version === "string") {
    output.add(`${node.package}@${node.version}`);
  }
  for (const [key, value] of Object.entries(node)) {
    if (key.startsWith("@")) {
      if (typeof value === "string" && /^\d/.test(value)) {
        output.add(`${key}@${value}`);
      } else if (Array.isArray(value)) {
        for (const version of value) {
          if (typeof version === "string") {
            output.add(`${key}@${version}`);
          }
        }
      }
    }
    collectStaged(value, output);
  }
}

function stagedPackages() {
  const output = new Set();
  const result = runNpm(["stage", "list", "--json"]);
  if (result.status !== 0) {
    return output;
  }
  try {
    collectStaged(JSON.parse(result.stdout), output);
  } catch {
    // Stage listing is best-effort; duplicate-stage handling below still protects reruns.
  }
  return output;
}

const manifests = new Map();
for (const tarball of findTarballs(directory)) {
  const manifest = packageManifest(tarball);
  manifests.set(tarball, manifest);
}

const ordered = [...manifests.entries()].sort(([, left], [, right]) => {
  const leftPlatform = left.name.includes("test-runtime-") ? 0 : 1;
  const rightPlatform = right.name.includes("test-runtime-") ? 0 : 1;
  if (leftPlatform !== rightPlatform) {
    return leftPlatform - rightPlatform;
  }
  return left.name.localeCompare(right.name);
});

const alreadyStaged = stagedPackages();

for (const [tarball, manifest] of ordered) {
  const id = `${manifest.name}@${manifest.version}`;
  if (isPublished(manifest.name, manifest.version)) {
    console.log(`Skipping ${id}: already published`);
    continue;
  }
  if (alreadyStaged.has(id)) {
    console.log(`Skipping ${id}: already staged`);
    continue;
  }

  console.log(`Staging ${id} from ${tarball}`);
  const result = runNpm([
    "stage",
    "publish",
    tarball,
    "--access",
    "public",
    "--provenance",
  ]);
  if (result.stdout) {
    process.stdout.write(result.stdout);
  }
  if (result.stderr) {
    process.stderr.write(result.stderr);
  }
  if (result.status === 0) {
    continue;
  }

  const combined = `${result.stdout ?? ""}\n${result.stderr ?? ""}`;
  if (/already staged|already published|EPUBLISHCONFLICT|E409|cannot publish over/i.test(combined)) {
    console.warn(`Skipping ${id}: npm reported it is already staged or published`);
    continue;
  }
  console.error(`Failed to stage ${id}`);
  process.exit(1);
}

console.log("All package tarballs are either staged or already published.");
