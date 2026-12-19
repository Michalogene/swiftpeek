"use strict";
// End to end against the real engine: set SWIFTPEEK_EXE to a built `swiftpeek` (CI does).
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");
const { run } = require("../lib/cli.js");
const { byFile, editorRoot } = require("../lib/diagnostics.js");
const { McpClient } = require("../lib/mcp.js");

const exe = process.env.SWIFTPEEK_EXE && path.resolve(process.env.SWIFTPEEK_EXE);
const skip = exe ? false : "SWIFTPEEK_EXE is not set";

test("diagnostics of a preview follow the file", { skip }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "swiftpeek-vscode-"));
  const file = path.join(dir, "ContentView.swift");
  const write = (body) =>
    fs.writeFileSync(file, `import SwiftUI\n\nstruct ContentView: View {\n    var body: some View {\n        ${body}\n    }\n}\n\n#Preview { ContentView() }\n`);
  fs.writeFileSync(path.join(dir, "Package.swift"), "// swift-tools-version: 5.9\n");
  let exits = 0;
  const client = new McpClient(exe, { version: "test", onExit: () => exits++ });
  const refresh = async () => {
    const opened = await client.call("open_preview", { path: file });
    const root = editorRoot(file, opened.file, opened.root);
    const { diagnostics } = await client.call("get_diagnostics");
    return byFile(diagnostics, root, file).get(file) ?? [];
  };
  try {
    write('Text("Hello")');
    assert.deepEqual((await refresh()).filter((d) => d.severity !== "info"), []);
    write('Text("Hello").sparkle()');
    const unknown = (await refresh()).find((d) => d.code === "runtime.unknown-modifier");
    assert.equal(unknown?.start.line, 4);
    await assert.rejects(client.call("open_preview", { path: path.join(dir, "Gone.swift") }), { code: "file.not-found" });
  } finally {
    client.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
  assert.equal(exits, 1);
});

test("doctor runs through the command", { skip }, async () => {
  const { output } = await run(exe, ["doctor", "--json"]);
  assert.ok(JSON.parse(output).checks.length > 2);
});
