import { spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const args = process.argv.slice(2);
const command = args[0];

const platformTargets = {
  "linux-x64": { os: "linux", cpu: "x64", libc: ["glibc"], executable: "pesa-test-runtime" },
  "linux-arm64": {
    os: "linux",
    cpu: "arm64",
    libc: ["glibc"],
    executable: "pesa-test-runtime",
  },
  "darwin-x64": { os: "darwin", cpu: "x64", executable: "pesa-test-runtime" },
  "darwin-arm64": { os: "darwin", cpu: "arm64", executable: "pesa-test-runtime" },
  "win32-x64": { os: "win32", cpu: "x64", executable: "pesa-test-runtime.exe" },
};

const platformPackages = Object.keys(platformTargets).map(
  (platform) => `@pesa-playground/test-runtime-${platform}`,
);

function getOption(name) {
  const index = args.indexOf(`--${name}`);
  if (index < 0 || !args[index + 1]) {
    throw new Error(`Missing required option --${name}`);
  }
  return args[index + 1];
}

function validateVersion(version) {
  if (!/^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(version)) {
    throw new Error(`Invalid release version: ${version}`);
  }
  return version;
}

function repositoryField() {
  return {
    type: "git",
    url: "git+https://github.com/OmentaElvis/pesa-playground.git",
  };
}

function packDirectory(stagingDir, outputDir) {
  mkdirSync(outputDir, { recursive: true });
  const destination = relative(stagingDir, outputDir) || ".";
  const result = spawnSync("npm", ["pack", "--pack-destination", destination], {
    cwd: stagingDir,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    shell: process.platform === "win32",
  });
  if (result.error) {
    throw new Error(`npm pack failed for ${stagingDir}: ${result.error.message}`);
  }
  if (result.status !== 0) {
    const details = [result.stderr, result.stdout]
      .map((value) => value?.trim())
      .filter(Boolean)
      .join("\n");
    throw new Error(
      `npm pack failed for ${stagingDir}${details ? `:\n${details}` : ""}`,
    );
  }
  const tarball = result.stdout.trim().split(/\r?\n/).at(-1);
  if (!tarball || !existsSync(join(outputDir, tarball))) {
    throw new Error(`npm pack did not produce a tarball for ${stagingDir}`);
  }
  console.log(`Packed ${tarball}`);
  return join(outputDir, tarball);
}

function prepareWrapper() {
  const version = validateVersion(getOption("version"));
  const output = resolve(getOption("output"));
  const sourcePackagePath = join(root, "packages/client/package.json");
  const sourceDist = join(root, "packages/client/dist");
  if (!existsSync(sourceDist)) {
    throw new Error("packages/client/dist is missing; build the test client first");
  }

  const packageJson = JSON.parse(readFileSync(sourcePackagePath, "utf8"));
  delete packageJson.private;
  packageJson.version = version;
  packageJson.license = "BSD-2-Clause";
  packageJson.repository = repositoryField();
  packageJson.optionalDependencies = Object.fromEntries(
    platformPackages.map((name) => [name, version]),
  );
  packageJson.publishConfig = { access: "public" };

  const stagingDir = join(output, `.staging-wrapper-${process.pid}`);
  rmSync(stagingDir, { recursive: true, force: true });
  mkdirSync(stagingDir, { recursive: true });
  try {
    cpSync(sourceDist, join(stagingDir, "dist"), { recursive: true });
    cpSync(join(root, "packages/client/README.md"), join(stagingDir, "README.md"));
    cpSync(join(root, "LICENSE"), join(stagingDir, "LICENSE"));
    writeFileSync(
      join(stagingDir, "package.json"),
      `${JSON.stringify(packageJson, null, 2)}\n`,
    );
    packDirectory(stagingDir, output);
  } finally {
    rmSync(stagingDir, { recursive: true, force: true });
  }
}

function preparePlatform() {
  const version = validateVersion(getOption("version"));
  const platform = getOption("platform");
  const target = platformTargets[platform];
  if (!target) {
    throw new Error(`Unsupported platform: ${platform}`);
  }
  const binary = resolve(getOption("binary"));
  if (!existsSync(binary)) {
    throw new Error(`Runtime binary not found: ${binary}`);
  }
  const output = resolve(getOption("output"));
  const packageName = `@pesa-playground/test-runtime-${platform}`;
  const stagingDir = join(output, `.staging-${platform}-${process.pid}`);
  rmSync(stagingDir, { recursive: true, force: true });
  mkdirSync(join(stagingDir, "bin"), { recursive: true });
  try {
    const destination = join(stagingDir, "bin", target.executable);
    cpSync(binary, destination);
    chmodSync(destination, 0o755);
    cpSync(join(root, "LICENSE"), join(stagingDir, "LICENSE"));
    writeFileSync(
      join(stagingDir, "README.md"),
      `# ${packageName}\n\nPesa Playground test runtime binary for ${platform}.\n\nThis package is installed automatically by \`@pesa-playground/test\` for matching platforms.\n`,
    );
    const packageJson = {
      name: packageName,
      version,
      description: `Pesa Playground test runtime binary for ${platform}.`,
      license: "BSD-2-Clause",
      repository: repositoryField(),
      os: [target.os],
      cpu: [target.cpu],
      ...(target.libc ? { libc: target.libc } : {}),
      files: ["bin", "README.md", "LICENSE"],
      engines: { node: ">=20" },
      publishConfig: { access: "public" },
    };
    writeFileSync(
      join(stagingDir, "package.json"),
      `${JSON.stringify(packageJson, null, 2)}\n`,
    );
    packDirectory(stagingDir, output);
  } finally {
    rmSync(stagingDir, { recursive: true, force: true });
  }
}

try {
  if (command === "wrapper") {
    prepareWrapper();
  } else if (command === "platform") {
    preparePlatform();
  } else {
    throw new Error("Usage: prepare-npm-packages.mjs <wrapper|platform> [options]");
  }
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
}
