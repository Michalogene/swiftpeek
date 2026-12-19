// Issue triage (docs/contributing/triage.md, ADR-0028): labels, missing information, what
// SwiftPeek already knows about the requested API, and related open requests.
//
//   node .github/scripts/triage.mjs                # an `issues` event (GITHUB_EVENT_PATH)
//   node .github/scripts/triage.mjs --sync-labels  # create / update the labels of labels.json
//
// The issue is untrusted text: it is only compared and searched here, never run, interpolated
// in a command or copied into a comment (except names found in our own documentation).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const MARKER = "<!-- swiftpeek-triage -->";
const ROOT = new URL("../../", import.meta.url);
const DOCS = "docs";

/** The answers of an issue form: `Map<question, answer>` (unanswered questions are left out). */
export function parseForm(body) {
  const answers = new Map();
  for (const part of `\n${(body ?? "").replaceAll("\r\n", "\n")}`.split("\n### ").slice(1)) {
    const end = part.indexOf("\n");
    const answer = end < 0 ? "" : part.slice(end).trim();
    if (answer && answer !== "_No response_") answers.set(part.slice(0, end).trim(), answer);
  }
  return answers;
}

const answerTo = (form, start) => [...form].find(([q]) => q.startsWith(start))?.[1] ?? "";

const AREAS = [
  [/floating window/i, "area: window"],
  [/mcp/i, "area: mcp"],
  [/cli|render \/ eval/i, "area: cli"],
  [/setup|doctor/i, "area: setup"],
  [/vs code/i, "area: vscode"],
];

/** Labels from the answers (the form itself already added `bug`, `api-coverage`…). */
export function labelsFor(form) {
  const labels = [];
  const where = answerTo(form, "Where does it happen");
  for (const [pattern, label] of AREAS) if (pattern.test(where)) labels.push(label);
  if (/\b(crash(es|ed)?|hangs?|hung|freez(e|es|ing)|froze|internal-error|panic(ked)?)\b/i.test(answerTo(form, "What happened"))) {
    labels.push("crash");
  }
  return labels;
}

/** Whether an answer holds the JSON report of `swiftpeek doctor --json`. */
export function hasDoctorReport(form) {
  const answer = answerTo(form, "`swiftpeek doctor");
  const json = answer.slice(answer.indexOf("{"), answer.lastIndexOf("}") + 1);
  try {
    const report = JSON.parse(json);
    return typeof report.version === "string" && Array.isArray(report.checks);
  } catch {
    return false;
  }
}

/** Names known to this version, from the generated docs: `Map<name, what it is>`. */
export function knownNames(read = (name) => readFileSync(new URL(`${DOCS}/${name}`, ROOT), "utf8")) {
  const known = new Map();
  const add = (name, text) => known.has(name) || known.set(name, text);
  let section = "";
  for (const line of read("compatibility.md").split(/\r?\n/)) {
    if (line.startsWith("## ")) section = line.slice(3);
    const cells = line.split("|").map((c) => c.trim());
    const spans = (text) => [...text.matchAll(/`([^`]+)`/g)].map((m) => m[1]);
    if (section === "Modules" && cells[1]?.startsWith("`")) {
      const [module] = spans(cells[1]);
      add(module, `the module is ${cells[2]} (${cells[3]})`);
      for (const stub of spans(cells[4])) add(stub, `a stub of \`${module}\`: it renders as a placeholder`);
    } else if (section === "Views" && line.startsWith("- ")) {
      for (const name of spans(line)) add(name, "a supported view");
    } else if (section === "Modifiers" && line.startsWith("- ")) {
      for (const name of spans(line)) add(name, "a supported modifier");
    } else if (section === "Devices" && cells[1]?.startsWith("`")) {
      add(spans(cells[1])[0], "a built-in device profile");
    }
  }
  for (const m of read("symbols.md").matchAll(/^\| `([^`]+)` \| `([^`]+)`.*\| (\w+) \|$/gm)) {
    add(m[1], `a mapped symbol, drawn with ${m[3]}'s \`${m[2]}\``);
  }
  return known;
}

/** The names a request is about: `.foo(bar:)`, `Map`, `bell.badge`, `iPhone 15 Pro`… */
export function requestedNames(form) {
  const names = new Set();
  for (const piece of answerTo(form, "Symbol name").split(/[,\n]/)) {
    const name = piece.replace(/[`"']/g, "").trim();
    if (/^[a-z0-9]+(\.[a-z0-9]+)*$/.test(name)) names.add(name);
  }
  const device = answerTo(form, "Device").match(/iphone[ \w()-]{1,40}/i);
  if (device) {
    names.add(device[0].trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/-+$/, ""));
  }
  // `import MapKit`, `Map(position:)`, `.sheet(item:)`: identifiers that are not argument labels.
  const api = answerTo(form, "API").replace(/\([^)]*\)/g, " ");
  for (const m of api.matchAll(/[A-Za-z_][A-Za-z0-9_]*/g)) {
    if (/^[A-Z]/.test(m[0]) || api[m.index - 1] === ".") names.add(m[0]);
  }
  for (const generic of ["SwiftUI", "View", "API"]) names.delete(generic);
  return [...names].slice(0, 8);
}

/** What to do with an issue: `{ labels, needsInfo, comment }` (no comment: `""`). */
export function triage(issue, { known, open = [] }) {
  const form = parseForm(issue.body);
  const has = (label) => issue.labels.some((l) => l.name === label);
  const notes = [];
  const needsInfo = has("bug") && !hasDoctorReport(form);
  if (needsInfo) {
    notes.push(
      "The `swiftpeek doctor --json` output is missing or incomplete. Please run it in a terminal and " +
        "edit the issue to add the whole JSON: it tells us the version and how SwiftPeek was started.",
    );
  }
  if (["api-coverage", "symbols", "devices"].some(has)) {
    const names = requestedNames(form);
    for (const name of names.filter((n) => known.has(n))) {
      notes.push(
        `\`${name}\` is already known to the development version: ${known.get(name)}. ` +
          "If it does not work in your file, the example and the diagnostics above will tell us why.",
      );
    }
    const related = open
      .filter((o) => o.number !== issue.number && !o.pull_request)
      .filter((o) => requestedNames(parseForm(o.body)).some((n) => names.includes(n)))
      .map((o) => `#${o.number}`)
      .slice(0, 5);
    if (related.length > 0) {
      notes.push(`Open requests that name the same thing: ${related.join(", ")}. If one covers yours, add your example there.`);
    }
    if (has("symbols") && !names.some((n) => known.has(n))) {
      notes.push("Mapping a symbol needs no Rust: [the guide](https://github.com/REPO/blob/main/docs/contributing/symbols.md) has the steps, if you would like to try.");
    }
  }
  const comment = notes.length === 0 ? "" : `${MARKER}\nThanks for the report!\n\n${notes.map((n) => `- ${n}`).join("\n")}\n\n<sub>Automatic triage; a person will read this too.</sub>`;
  return { labels: labelsFor(form), needsInfo, comment };
}

/** A minimal GitHub REST client for one repository. */
export function github(repository, token, fetch = globalThis.fetch) {
  return async (method, path, body) => {
    const response = await fetch(`https://api.github.com/repos/${repository}${path}`, {
      method,
      headers: {
        accept: "application/vnd.github+json",
        authorization: `Bearer ${token}`,
        "x-github-api-version": "2022-11-28",
        "user-agent": "swiftpeek-triage",
      },
      body: body && JSON.stringify(body),
    });
    if (!response.ok) {
      const error = new Error(`${method} ${path}: ${response.status}`);
      error.status = response.status;
      throw error;
    }
    return response.status === 204 ? undefined : response.json();
  };
}

/** Applies the triage of an `issues` event. */
export async function handle(event, api, { repository, known }) {
  const { action, issue } = event;
  const kinds = ["api-coverage", "symbols", "devices"].filter((k) => issue.labels.some((l) => l.name === k));
  const open = [];
  for (const kind of kinds) open.push(...(await api("GET", `/issues?state=open&per_page=100&labels=${kind}`)));
  const result = triage(issue, { known, open });
  const path = `/issues/${issue.number}`;

  const add = action === "opened" ? [...result.labels] : [];
  const waiting = issue.labels.some((l) => l.name === "needs-info");
  if (result.needsInfo && !waiting) add.push("needs-info");
  if (add.length > 0) await api("POST", `${path}/labels`, { labels: add });
  if (!result.needsInfo && waiting) await api("DELETE", `${path}/labels/needs-info`);

  const comments = await api("GET", `${path}/comments?per_page=100`);
  const mine = comments.find((c) => c.user?.type === "Bot" && c.body.startsWith(MARKER));
  const body = result.comment.replaceAll("REPO", repository);
  if (mine && body === "") await api("DELETE", `/issues/comments/${mine.id}`);
  else if (mine && mine.body !== body) await api("PATCH", `/issues/comments/${mine.id}`, { body });
  else if (!mine && body !== "") await api("POST", `${path}/comments`, { body });
}

/** Creates or updates the repository's labels; others are left alone. */
export async function syncLabels(labels, api) {
  for (const label of labels) {
    const { name, color, description } = label;
    try {
      await api("PATCH", `/labels/${encodeURIComponent(name)}`, { color, description });
    } catch (e) {
      if (e.status !== 404) throw e;
      await api("POST", "/labels", { name, color, description });
    }
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const repository = process.env.GITHUB_REPOSITORY;
  const api = github(repository, process.env.GITHUB_TOKEN);
  if (process.argv.includes("--sync-labels")) {
    await syncLabels(JSON.parse(readFileSync(new URL(".github/labels.json", ROOT), "utf8")), api);
  } else {
    const event = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, "utf8"));
    await handle(event, api, { repository, known: knownNames() });
  }
}
