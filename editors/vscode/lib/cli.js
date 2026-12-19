"use strict";
// Finding and running the `swiftpeek` command. No `vscode` import: tested with plain Node.

const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

/**
 * The absolute path of the executable, or `undefined`.
 *
 * `PATH` is searched here instead of by `spawn`: on Windows that also looks in the working
 * directory, so a repository could ship its own `swiftpeek.exe` and have it run.
 */
function findExecutable(configured, env = process.env, platform = process.platform, isFile = isRegularFile) {
  const p = platform === "win32" ? path.win32 : path.posix;
  const setting = (configured ?? "").trim();
  if (setting) return p.isAbsolute(setting) && isFile(setting) ? setting : undefined;
  const name = platform === "win32" ? "swiftpeek.exe" : "swiftpeek";
  const key = Object.keys(env).find((k) => (platform === "win32" ? k.toUpperCase() === "PATH" : k === "PATH"));
  for (const entry of ((key && env[key]) || "").split(p.delimiter)) {
    const dir = entry.replace(/^"(.*)"$/, "$1");
    if (!p.isAbsolute(dir)) continue;
    const file = p.join(dir, name);
    if (isFile(file)) return file;
  }
  return undefined;
}

function isRegularFile(file) {
  try {
    return fs.statSync(file).isFile();
  } catch {
    return false;
  }
}

/** Runs `exe args…` to its end: `{ code, output }`, stdout and stderr in order of arrival. */
function run(exe, args, options = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(exe, args, { cwd: options.cwd, windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    const chunks = [];
    child.stdout.on("data", (c) => chunks.push(c));
    child.stderr.on("data", (c) => chunks.push(c));
    child.on("error", reject);
    const finish = () => {
      resolve({ code: child.exitCode ?? -1, output: Buffer.concat(chunks).toString("utf8") });
      child.stdout.destroy();
      child.stderr.destroy();
    };
    // `close` means the output is complete, but the window app started by `swiftpeek <file>`
    // can inherit the pipes and keep them open: do not wait for it after the command's exit.
    child.on("close", finish);
    child.on("exit", () => setTimeout(finish, options.drainMs ?? 500).unref());
  });
}

module.exports = { findExecutable, run };
