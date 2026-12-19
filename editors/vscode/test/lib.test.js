"use strict";
const assert = require("node:assert/strict");
const path = require("node:path");
const test = require("node:test");
const { findExecutable, run } = require("../lib/cli.js");
const { byFile, editorRoot, RefreshQueue } = require("../lib/diagnostics.js");
const { McpClient } = require("../lib/mcp.js");

test("the executable comes from the setting, else from PATH", () => {
  const files = new Set(["C:\\Tools\\swiftpeek.exe", "D:\\x\\swiftpeek.exe"]);
  const find = (setting, env) => findExecutable(setting, env, "win32", (f) => files.has(f));
  assert.equal(find("D:\\x\\swiftpeek.exe", {}), "D:\\x\\swiftpeek.exe");
  assert.equal(find("", { Path: 'C:\\Windows;"C:\\Tools"' }), "C:\\Tools\\swiftpeek.exe");
  assert.equal(find("", { Path: "C:\\Windows" }), undefined);
  assert.equal(find(undefined, {}), undefined);
  // A wrong setting is an error, not a silent fallback.
  assert.equal(find("D:\\gone.exe", { Path: "C:\\Tools" }), undefined);
  assert.equal(
    findExecutable("", { PATH: "/usr/bin:/opt/sp" }, "linux", (f) => f === "/opt/sp/swiftpeek"),
    "/opt/sp/swiftpeek",
  );
});

test("an executable of the opened repository is never picked up", () => {
  const everything = () => true;
  for (const entry of [".", "", "bin", "..\\tools"]) {
    assert.equal(findExecutable("", { Path: entry }, "win32", everything), undefined, entry);
  }
  assert.equal(findExecutable("bin\\swiftpeek.exe", {}, "win32", everything), undefined);
});

test("run returns the whole output and the exit code", async () => {
  const script = 'process.stdout.write("x".repeat(300000)); process.stderr.write("err"); process.exitCode = 3;';
  const { code, output } = await run(process.execPath, ["-e", script]);
  assert.equal(code, 3);
  assert.equal(output.length, 300003);
  await assert.rejects(run(path.join(__dirname, "missing.exe"), []));
});

test("run does not wait for a background process that kept the pipes", async () => {
  const grandchild = "setTimeout(() => {}, 20000)";
  const script = `const c = require("node:child_process").spawn(process.execPath, ["-e", ${JSON.stringify(grandchild)}], { detached: true, stdio: "inherit" }); console.log(c.pid); c.unref();`;
  const start = Date.now();
  const { code, output } = await run(process.execPath, ["-e", script]);
  process.kill(Number(output));
  assert.equal(code, 0);
  assert.ok(Date.now() - start < 15000);
});

test("diagnostics are grouped by file with 0-based ranges", () => {
  const range = { start: { line: 4, column: 1 }, end: { line: 4, column: 14 } };
  const files = byFile(
    [
      { code: "import.unsupported", severity: "warning", message: "No UIKit.", hint: "Keep it.", file: "App/A.swift", range },
      { code: "hig.contrast", severity: "info", message: "Low contrast." },
      { code: "x", severity: "error", message: "Empty range.", file: "App/A.swift", range: { start: range.start, end: range.start } },
    ],
    "C:\\proj",
    "C:\\proj\\App\\B.swift",
    path.win32,
  );
  assert.deepEqual([...files.keys()], ["C:\\proj\\App\\A.swift", "C:\\proj\\App\\B.swift"]);
  const [first, empty] = files.get("C:\\proj\\App\\A.swift");
  assert.deepEqual(first.start, { line: 3, character: 0 });
  assert.deepEqual(first.end, { line: 3, character: 13 });
  assert.equal(first.message, "No UIKit.\nKeep it.");
  assert.deepEqual(empty.end, { line: 3, character: 1 });
  assert.deepEqual(files.get("C:\\proj\\App\\B.swift")[0].start, { line: 0, character: 0 });
  assert.equal(byFile(undefined, "/", "/a").size, 0);
});

test("files keep the path the editor opened them with", () => {
  const win = (previewed, file) => editorRoot(previewed, file, "C:\\canonical", path.win32);
  assert.equal(win("C:\\Users\\RUNNER~1\\p\\App\\B.swift", "App/B.swift"), "C:\\Users\\RUNNER~1\\p");
  assert.equal(win("c:\\p\\app\\b.swift", "App/B.swift"), "c:\\p");
  // The file itself is a link to another name: the canonical root is all there is.
  assert.equal(win("C:\\links\\Other.swift", "App/B.swift"), "C:\\canonical");
  assert.equal(editorRoot("/tmp/link/B.swift", "B.swift", "/private/p", path.posix), "/tmp/link");
  assert.equal(editorRoot("/B.swift", "B.swift", "/", path.posix), "/");
});

test("quick saves are merged and refreshes never overlap", async () => {
  const log = [];
  let active = 0;
  const queue = new RefreshQueue(async (file) => {
    assert.equal(++active, 1);
    log.push(file);
    await new Promise(setImmediate);
    active--;
  });
  queue.push("a");
  queue.push("b");
  queue.push("b");
  await queue.push("a");
  assert.deepEqual(log, ["a", "b", "a"]);
  await queue.push("c");
  assert.deepEqual(log, ["a", "b", "a", "c"]);
});

test("a server that dies fails the calls instead of hanging", async () => {
  let exits = 0;
  const client = new McpClient(process.execPath, { args: ["-e", "process.exit(7)"], onExit: () => exits++ });
  await assert.rejects(client.call("capabilities"), /exited|EPIPE|EOF|write/);
  await assert.rejects(client.call("capabilities"));
  assert.equal(exits, 1);
});
