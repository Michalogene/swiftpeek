"use strict";
// A minimal MCP client over stdio for `swiftpeek mcp --headless`: one JSON-RPC message per line.
// The window's wire format is internal (ADR-0012); MCP is the public surface.

const { spawn } = require("node:child_process");

const PROTOCOL_VERSION = "2025-11-25";

class McpClient {
  /** Starts `exe args…`; `onExit` runs once when the server is gone. */
  constructor(exe, { args = ["mcp", "--headless"], cwd, version = "0", onExit = () => {} } = {}) {
    this.pending = new Map();
    this.nextId = 1;
    this.buffer = "";
    this.closed = false;
    this.onExit = onExit;
    this.child = spawn(exe, args, { cwd, windowsHide: true, stdio: ["pipe", "pipe", "ignore"] });
    this.child.stdout.setEncoding("utf8");
    this.child.stdout.on("data", (text) => this.receive(text));
    this.child.stdin.on("error", (e) => this.close(e));
    this.child.on("error", (e) => this.close(e));
    this.child.on("exit", (code) => this.close(new Error(`swiftpeek mcp exited (code ${code})`)));
    this.ready = this.request("initialize", {
      protocolVersion: PROTOCOL_VERSION,
      capabilities: {},
      clientInfo: { name: "swiftpeek-vscode", version },
    }).then(() => this.send({ jsonrpc: "2.0", method: "notifications/initialized" }));
    this.ready.catch(() => {}); // reported by the first call
  }

  receive(text) {
    this.buffer += text;
    let end;
    while ((end = this.buffer.indexOf("\n")) >= 0) {
      const line = this.buffer.slice(0, end).trim();
      this.buffer = this.buffer.slice(end + 1);
      if (!line) continue;
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        continue;
      }
      const waiter = this.pending.get(message.id);
      if (!waiter) continue;
      this.pending.delete(message.id);
      if (message.error) waiter.reject(new Error(message.error.message));
      else waiter.resolve(message.result);
    }
  }

  send(message) {
    if (!this.closed) this.child.stdin.write(`${JSON.stringify(message)}\n`);
  }

  request(method, params) {
    if (this.closed) return Promise.reject(new Error("swiftpeek mcp is not running"));
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.send({ jsonrpc: "2.0", id, method, params });
    });
  }

  /** Calls a tool; its structured data, or an `Error` with the tool's `code`. */
  async call(tool, args = {}) {
    await this.ready;
    const result = await this.request("tools/call", { name: tool, arguments: args });
    const data = result.structuredContent ?? {};
    if (result.isError) {
      const error = new Error(data.error?.message ?? `${tool} failed`);
      error.code = data.error?.code;
      throw error;
    }
    return data;
  }

  close(reason = new Error("closed")) {
    if (this.closed) return;
    this.closed = true;
    for (const { reject } of this.pending.values()) reject(reason);
    this.pending.clear();
    this.child.stdin.end();
    this.child.kill();
    this.onExit();
  }
}

module.exports = { McpClient };
