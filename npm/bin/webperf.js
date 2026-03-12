#!/usr/bin/env node

const { execFileSync } = require("child_process");
const path = require("path");
const fs = require("fs");

const nativeBin = path.join(__dirname, "..", "native", "webperf");

if (!fs.existsSync(nativeBin)) {
  console.error(
    "webperf binary not found. Try reinstalling: npm install -g webperf-cli"
  );
  process.exit(1);
}

try {
  execFileSync(nativeBin, process.argv.slice(2), { stdio: "inherit" });
} catch (err) {
  process.exit(err.status || 1);
}
