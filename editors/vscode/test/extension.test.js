"use strict";
// The extension against a fake `vscode` module: what it registers, and that package.json agrees.
const assert = require("node:assert/strict");
const Module = require("node:module");
const test = require("node:test");
const manifest = require("../package.json");

function fakeVscode(settings) {
  const seen = { commands: new Map(), providers: new Map(), errors: [], info: [], saved: [] };
  const disposable = { dispose() {} };
  class Uri {
    constructor(fsPath, scheme = "file") {
      Object.assign(this, { fsPath, scheme });
    }
    static file(p) {
      return new Uri(p);
    }
    static parse(s) {
      return new Uri(s, s.split(":")[0]);
    }
  }
  const api = {
    Uri,
    window: {
      activeTextEditor: undefined,
      createOutputChannel: () => ({ appendLine() {}, show() {}, dispose() {} }),
      showErrorMessage: async (m) => void seen.errors.push(m),
      showInformationMessage: async (m) => void seen.info.push(m),
    },
    languages: {
      createDiagnosticCollection: () => ({ set() {}, delete() {}, clear() {}, dispose() {} }),
    },
    workspace: {
      textDocuments: [],
      getConfiguration: () => ({ get: (k) => settings[k] }),
      onDidSaveTextDocument: () => disposable,
      onDidChangeConfiguration: () => disposable,
    },
    commands: {
      registerCommand: (id, f) => (seen.commands.set(id, f), disposable),
      executeCommand: async () => {},
    },
    env: { openExternal: async () => true },
    lm: {
      registerMcpServerDefinitionProvider: (id, p) => (seen.providers.set(id, p), disposable),
    },
    McpStdioServerDefinition: class {
      constructor(label, command, args, env, version) {
        Object.assign(this, { label, command, args, env, version });
      }
    },
  };
  return { api, seen };
}

function load(api) {
  const original = Module._load;
  Module._load = function (request, ...rest) {
    return request === "vscode" ? api : original.call(this, request, ...rest);
  };
  try {
    delete require.cache[require.resolve("../extension.js")];
    return require("../extension.js");
  } finally {
    Module._load = original;
  }
}

const context = () => ({ subscriptions: [], extension: { packageJSON: manifest } });

test("commands, settings and MCP provider match package.json", () => {
  const { api, seen } = fakeVscode({ path: process.execPath });
  load(api).activate(context());
  assert.deepEqual([...seen.commands.keys()].sort(), manifest.contributes.commands.map((c) => c.command).sort());
  const ids = manifest.contributes.mcpServerDefinitionProviders.map((p) => p.id);
  assert.deepEqual([...seen.providers.keys()], ids);
  const [server] = seen.providers.get(ids[0]).provideMcpServerDefinitions();
  assert.equal(server.command, process.execPath);
  assert.deepEqual(server.args, ["mcp"]);
  // The path of a program to run must not be settable by a repository.
  assert.equal(manifest.contributes.configuration.properties["swiftpeek.path"].scope, "machine");
});

test("without the command, opening a preview explains how to get it", async () => {
  const { api, seen } = fakeVscode({ path: "/nowhere/swiftpeek" });
  load(api).activate(context());
  const open = seen.commands.get("swiftpeek.openPreview");
  await open();
  assert.match(seen.info[0], /\.swift file/);
  await open(api.Uri.file("/p/ContentView.swift"));
  assert.match(seen.errors[0], /swiftpeek\.path/);
  assert.deepEqual(seen.providers.get("swiftpeek.mcp").provideMcpServerDefinitions(), []);
});

test("editors without the MCP API still activate", () => {
  const { api, seen } = fakeVscode({});
  delete api.lm;
  load(api).activate(context());
  assert.equal(seen.commands.size, 4);
});
