"use strict";
// SwiftPeek for VS Code: a thin client of the `swiftpeek` command and its MCP server.

const path = require("node:path");
const vscode = require("vscode");
const { findExecutable, run } = require("./lib/cli.js");
const { byFile, editorRoot, RefreshQueue } = require("./lib/diagnostics.js");
const { McpClient } = require("./lib/mcp.js");

const INSTALL_URL = "https://github.com/Michalogene/swiftpeek#quickstart-60-seconds";

function activate(context) {
  const version = context.extension.packageJSON.version;
  const log = vscode.window.createOutputChannel("SwiftPeek");
  const problems = vscode.languages.createDiagnosticCollection("swiftpeek");
  context.subscriptions.push(log, problems);

  const settings = () => vscode.workspace.getConfiguration("swiftpeek");
  const locate = () => findExecutable(settings().get("path"));

  /** The executable, or `undefined` after telling the user how to get it. */
  async function executable() {
    const exe = locate();
    if (exe) return exe;
    const configured = settings().get("path");
    const choice = await vscode.window.showErrorMessage(
      configured
        ? `SwiftPeek: "swiftpeek.path" is not an absolute path to a file: ${configured}`
        : "SwiftPeek: the swiftpeek command is not on PATH. Install it, or set its path.",
      "How to Install",
      "Set Path",
    );
    if (choice === "How to Install") vscode.env.openExternal(vscode.Uri.parse(INSTALL_URL));
    if (choice === "Set Path") vscode.commands.executeCommand("workbench.action.openSettings", "swiftpeek.path");
    return undefined;
  }

  /** Runs the command and logs it; shows the log when it fails. */
  async function swiftpeek(exe, args, cwd) {
    log.appendLine(`> swiftpeek ${args.join(" ")}`);
    try {
      const result = await run(exe, args, { cwd });
      if (result.output) log.appendLine(result.output.trimEnd());
      return result;
    } catch (e) {
      log.appendLine(String(e));
      return { code: -1, output: String(e) };
    }
  }

  function failed(what) {
    vscode.window.showErrorMessage(`SwiftPeek: ${what}`, "Show Log").then((c) => c && log.show());
  }

  // --- Problems panel -------------------------------------------------------------------------

  let client;
  const previewed = new Set();
  /** Files whose diagnostics came from the last refresh of a previewed file. */
  const reported = new Map();

  function show(file, files) {
    const old = reported.get(file) ?? [];
    reported.set(file, [...files.keys()]);
    for (const gone of old) if (!files.has(gone)) problems.delete(vscode.Uri.file(gone));
    for (const [target, items] of files) {
      problems.set(
        vscode.Uri.file(target),
        items.map((i) => {
          const d = new vscode.Diagnostic(
            new vscode.Range(i.start.line, i.start.character, i.end.line, i.end.character),
            i.message,
            {
              error: vscode.DiagnosticSeverity.Error,
              warning: vscode.DiagnosticSeverity.Warning,
            }[i.severity] ?? vscode.DiagnosticSeverity.Information,
          );
          d.source = "swiftpeek";
          d.code = i.code;
          return d;
        }),
      );
    }
  }

  const queue = new RefreshQueue(async (file) => {
    const exe = locate();
    if (!exe || !settings().get("diagnostics")) return;
    try {
      client ??= new McpClient(exe, {
        version,
        onExit: () => {
          client = undefined;
        },
      });
      const opened = await client.call("open_preview", { path: file });
      const root = editorRoot(file, opened.file, opened.root);
      const { diagnostics } = await client.call("get_diagnostics");
      show(file, byFile(diagnostics, root, file));
    } catch (e) {
      log.appendLine(`diagnostics of ${file}: ${e.message}`);
      show(file, new Map());
    }
  });

  function clearProblems() {
    previewed.clear();
    reported.clear();
    problems.clear();
    client?.close();
  }

  // --- Commands -------------------------------------------------------------------------------

  async function openPreview(uri) {
    const target = uri instanceof vscode.Uri ? uri : vscode.window.activeTextEditor?.document.uri;
    if (target?.scheme !== "file" || !target.fsPath.toLowerCase().endsWith(".swift")) {
      vscode.window.showInformationMessage("SwiftPeek: open a .swift file first.");
      return;
    }
    const exe = await executable();
    if (!exe) return;
    const file = target.fsPath;
    // SwiftPeek reads the file from disk, like Run does.
    const open = vscode.workspace.textDocuments.find((d) => d.uri.fsPath === file);
    if (open?.isDirty) await open.save();
    const { code } = await swiftpeek(exe, [file], path.dirname(file));
    if (code !== 0) {
      failed("the preview window did not open.");
      return;
    }
    previewed.add(file);
    await queue.push(file);
  }

  async function quit() {
    const exe = await executable();
    if (!exe) return;
    const { code } = await swiftpeek(exe, ["quit"]);
    if (code !== 0) failed("the window app did not close.");
    clearProblems();
  }

  async function doctor() {
    const exe = await executable();
    if (!exe) return;
    const uri = vscode.window.activeTextEditor?.document.uri;
    const file = uri?.scheme === "file" && uri.fsPath.endsWith(".swift") ? [uri.fsPath] : [];
    log.show(true);
    await swiftpeek(exe, ["doctor", ...file]);
  }

  async function setupAgent() {
    const exe = await executable();
    if (!exe) return;
    const agent = await vscode.window.showQuickPick(
      [
        { label: "Claude Code", id: "claude" },
        { label: "Cursor", id: "cursor" },
        { label: "Codex", id: "codex" },
      ],
      { placeHolder: "Which agent should get SwiftPeek's tools?" },
    );
    if (!agent) return;
    // The change is shown before anything is written (ADR-0013).
    const preview = await swiftpeek(exe, ["setup", agent.id, "--dry-run"]);
    const choice = await vscode.window.showInformationMessage(
      `Add SwiftPeek to ${agent.label}'s MCP servers?`,
      { modal: true, detail: preview.output.trim() },
      "Add",
    );
    if (choice !== "Add") return;
    const { code } = await swiftpeek(exe, ["setup", agent.id]);
    if (code !== 0) failed(`${agent.label} was not configured.`);
    else vscode.window.showInformationMessage(`SwiftPeek: ${agent.label} is configured. Restart it to load the tools.`);
  }

  const commands = { openPreview, quit, doctor, setupAgent };
  for (const [name, handler] of Object.entries(commands)) {
    context.subscriptions.push(vscode.commands.registerCommand(`swiftpeek.${name}`, handler));
  }

  context.subscriptions.push(
    vscode.workspace.onDidSaveTextDocument((d) => {
      if (previewed.has(d.uri.fsPath)) queue.push(d.uri.fsPath);
    }),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration("swiftpeek.path") || e.affectsConfiguration("swiftpeek.diagnostics")) {
        client?.close();
        problems.clear();
        for (const file of previewed) queue.push(file);
      }
    }),
    { dispose: () => client?.close() },
  );

  // --- MCP server for the editor's own agent ----------------------------------------------------

  // Editors based on an older VS Code do not have the API; `setup` covers them.
  if (vscode.lm?.registerMcpServerDefinitionProvider) {
    context.subscriptions.push(
      vscode.lm.registerMcpServerDefinitionProvider("swiftpeek.mcp", {
        provideMcpServerDefinitions() {
          const exe = locate();
          return exe ? [new vscode.McpStdioServerDefinition("SwiftPeek", exe, ["mcp"], {}, version)] : [];
        },
      }),
    );
  }
}

function deactivate() {}

module.exports = { activate, deactivate };
