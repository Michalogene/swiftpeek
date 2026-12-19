"use strict";
// SwiftPeek diagnostics for the Problems panel. No `vscode` import: tested with plain Node.

const path = require("node:path");

/**
 * Diagnostics of `get_diagnostics` grouped by absolute file: `Map<file, item[]>`, where an item
 * has 0-based positions (`VS Code` counts from 0, SwiftPeek from 1). Files of the answer are
 * relative to the project `root`; a diagnostic about no file belongs to the previewed one.
 */
function byFile(list, root, previewed, p = path) {
  const files = new Map();
  for (const d of list ?? []) {
    const file = d.file ? p.resolve(root, d.file) : previewed;
    const start = position(d.range?.start);
    const end = d.range?.end ? position(d.range.end) : start;
    const item = {
      start,
      end: end.line < start.line || (end.line === start.line && end.character <= start.character)
        ? { line: start.line, character: start.character + 1 }
        : end,
      message: d.hint ? `${d.message}\n${d.hint}` : d.message,
      severity: d.severity,
      code: d.code,
    };
    if (!files.has(file)) files.set(file, []);
    files.get(file).push(item);
  }
  return files;
}

function position(p) {
  return {
    line: Math.max(0, (p?.line ?? 1) - 1),
    character: Math.max(0, (p?.column ?? 1) - 1),
  };
}

/**
 * The project root as the editor spells it. SwiftPeek answers with the canonical root, but the editor
 * may have opened the folder through a link or a short name (`C:\\Users\\RUNNER~1`): its files
 * must keep the paths it knows. `file` is the previewed file relative to that root.
 */
function editorRoot(previewed, file, root, p = path) {
  const parts = file.split("/");
  const own = previewed.split(p.sep);
  const same = (a, b) => a === b || (p.sep === "\\" && a.toLowerCase() === b.toLowerCase());
  const tail = own.slice(-parts.length);
  if (own.length <= parts.length || !parts.every((part, i) => same(part, tail[i]))) return root;
  return own.slice(0, -parts.length).join(p.sep) || p.sep;
}

/**
 * Runs `refresh(file)` one at a time; requests for a file that arrive while it is waiting are
 * merged (ten quick saves make at most two refreshes).
 */
class RefreshQueue {
  constructor(refresh) {
    this.refresh = refresh;
    this.waiting = new Set();
    this.running = undefined;
  }

  push(file) {
    this.waiting.add(file);
    this.running ??= this.drain().finally(() => {
      this.running = undefined;
    });
    return this.running;
  }

  async drain() {
    while (this.waiting.size > 0) {
      const [file] = this.waiting;
      this.waiting.delete(file);
      await this.refresh(file);
    }
  }
}

module.exports = { byFile, editorRoot, RefreshQueue };
