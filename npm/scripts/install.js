#!/usr/bin/env node

const https = require("https");
const fs = require("fs");
const path = require("path");
const { execSync } = require("child_process");
const os = require("os");
const zlib = require("zlib");

const VERSION = require("../package.json").version;
const REPO = "ff-vivek/webperf-cli";
const BIN_DIR = path.join(__dirname, "..", "native");
const BIN_PATH = path.join(BIN_DIR, "webperf");

function getPlatformAsset() {
  const platform = os.platform();
  const arch = os.arch();

  if (platform === "darwin") {
    return `webperf-macos-universal.tar.gz`;
  }

  if (platform === "linux") {
    const archSuffix = arch === "arm64" ? "aarch64" : "x86_64";
    return `webperf-linux-${archSuffix}.tar.gz`;
  }

  throw new Error(
    `Unsupported platform: ${platform}-${arch}. ` +
      `Please build from source: https://github.com/${REPO}#from-source`
  );
}

function fetch(url) {
  return new Promise((resolve, reject) => {
    https
      .get(url, { headers: { "User-Agent": "webperf-cli-npm" } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
          return fetch(res.headers.location).then(resolve, reject);
        }
        if (res.statusCode !== 200) {
          return reject(new Error(`HTTP ${res.statusCode} fetching ${url}`));
        }
        const chunks = [];
        res.on("data", (chunk) => chunks.push(chunk));
        res.on("end", () => resolve(Buffer.concat(chunks)));
        res.on("error", reject);
      })
      .on("error", reject);
  });
}

async function extractTarGz(buffer, destDir) {
  const tmpFile = path.join(os.tmpdir(), `webperf-${Date.now()}.tar.gz`);
  fs.writeFileSync(tmpFile, buffer);
  try {
    execSync(`tar xzf "${tmpFile}" -C "${destDir}"`, { stdio: "pipe" });
  } finally {
    fs.unlinkSync(tmpFile);
  }
}

async function main() {
  // Skip if binary already exists (e.g. re-running postinstall)
  if (fs.existsSync(BIN_PATH)) {
    try {
      const version = execSync(`"${BIN_PATH}" --version`, { encoding: "utf8" }).trim();
      if (version.includes(VERSION)) {
        return;
      }
    } catch {
      // binary exists but broken, re-download
    }
  }

  const asset = getPlatformAsset();
  const url = `https://github.com/${REPO}/releases/download/v${VERSION}/${asset}`;

  console.log(`Downloading webperf v${VERSION} for ${os.platform()}-${os.arch()}...`);

  const buffer = await fetch(url);

  fs.mkdirSync(BIN_DIR, { recursive: true });

  await extractTarGz(buffer, BIN_DIR);

  fs.chmodSync(BIN_PATH, 0o755);

  console.log(`webperf v${VERSION} installed successfully.`);
}

main().catch((err) => {
  console.error(`Failed to install webperf: ${err.message}`);
  console.error(
    `You can install manually from: https://github.com/${REPO}/releases`
  );
  process.exit(1);
});
