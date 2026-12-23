import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import test from "node:test";
import { github, handle, hasDoctorReport, knownNames, labelsFor, parseForm, requestedNames, syncLabels, triage } from "./triage.mjs";

const root = new URL("../../", import.meta.url);
const text = (path) => readFileSync(new URL(path, root), "utf8").replaceAll("\r\n", "\n");
const form = (answers) => Object.entries(answers).map(([q, a]) => `### ${q}\n\n${a}`).join("\n\n");
const DOCTOR = "`swiftpeek doctor --json` output";
const REPORT = '```json\n{ "version": "0.1.0", "checks": [], "failures": 0 }\n```';
const known = knownNames();

/** An in-memory GitHub: the calls it got, and the answers to reads. */
function fake({ open = [], comments = [] } = {}) {
  const calls = [];
  const api = async (method, path, body) => {
    if (method === "GET") return path.includes("/comments") ? comments : open;
    calls.push(body === undefined ? [method, path] : [method, path, body]);
  };
  return { api, calls };
}
const issue = (number, labels, body) => ({ number, labels: labels.map((name) => ({ name })), body });
const run = (action, i, gh) => handle({ action, issue: i }, gh.api, { repository: "o/r", known });

test("the script reads the questions the forms ask", () => {
  // The prefixes the script looks for, per form.
  const questions = {
    "bug_report.yml": ["What happened", "`swiftpeek doctor", "Where does it happen"],
    "swiftui_support.yml": ["API"],
    "symbol_request.yml": ["Symbol name"],
    "device_request.yml": ["Device"],
  };
  for (const [file, prefixes] of Object.entries(questions)) {
    const labels = [...text(`.github/ISSUE_TEMPLATE/${file}`).matchAll(/^ {6}label: "?(.+?)"?$/gm)].map((m) => m[1]);
    for (const p of prefixes) assert.ok(labels.some((l) => l.startsWith(p)), `${file}: ${p}`);
  }
  // Every choice of "Where does it happen?" gets an area.
  const choices = [...text(".github/ISSUE_TEMPLATE/bug_report.yml").matchAll(/^ {8}- (.+)$/gm)].map((m) => m[1]);
  assert.equal(choices.length, 6);
  for (const c of choices) {
    assert.ok(labelsFor(new Map([["Where does it happen?", c]])).length >= 1, c);
  }
});

test("every label in use is declared", () => {
  const declared = new Set(JSON.parse(text(".github/labels.json")).map((l) => l.name));
  const used = new Set(["crash", "needs-info"]);
  for (const file of readdirSync(new URL(".github/ISSUE_TEMPLATE/", root))) {
    const labels = text(`.github/ISSUE_TEMPLATE/${file}`).match(/^labels: (\[.*\])$/m);
    for (const l of labels ? JSON.parse(labels[1]) : []) used.add(l);
  }
  for (const m of text(".github/scripts/triage.mjs").matchAll(/"(area: \w+)"/g)) used.add(m[1]);
  assert.ok(used.size > 8);
  for (const label of used) assert.ok(declared.has(label), label);
});

test("the generated docs give the known names", () => {
  assert.ok(known.size > 1500, `${known.size} names`);
  assert.match(known.get("NavigationStack"), /supported view/);
  assert.match(known.get("sheet"), /supported modifier/);
  assert.match(known.get("WebKit"), /module is unsupported/);
  assert.match(known.get("MapKit"), /module is partial/);
  assert.match(known.get("PhotosPicker"), /supported view/);
  assert.match(known.get("Marker"), /stub of `MapKit`/);
  assert.match(known.get("heart.fill"), /Phosphor's `heart`/);
  assert.match(known.get("iphone-air"), /device/);
});

test("names are read from the answers", () => {
  const names = (q, a) => requestedNames(new Map([[q, a]]));
  assert.deepEqual(names("API", ".matchedGeometryEffect(id:in:), Grid, Swift Charts BarMark"), ["matchedGeometryEffect", "Grid", "Swift", "Charts", "BarMark"]);
  assert.deepEqual(names("Symbol name", "`bell.badge`, heart\nsome words here, @everyone"), ["bell.badge", "heart"]);
  assert.deepEqual(names("Device", "iPhone 17 Pro Max"), ["iphone-17-pro-max"]);
});

test("a complete bug gets its area and no comment", async () => {
  const gh = fake();
  await run("opened", issue(1, ["bug"], form({
    "What happened, and what did you expect?": "It crashes when I tap.",
    [DOCTOR]: REPORT,
    "Where does it happen?": "Floating window (swiftpeek <file>), MCP headless (swiftpeek mcp --headless)",
  })), gh);
  assert.deepEqual(gh.calls, [["POST", "/issues/1/labels", { labels: ["area: window", "area: mcp", "crash"] }]]);
});

test("a bug without the doctor report waits for it, then is released", async () => {
  const body = form({ "What happened, and what did you expect?": "Wrong color", [DOCTOR]: "_No response_" });
  assert.equal(hasDoctorReport(parseForm(body)), false);
  const first = fake();
  await run("opened", issue(2, ["bug"], body), first);
  assert.deepEqual(first.calls[0], ["POST", "/issues/2/labels", { labels: ["needs-info"] }]);
  assert.match(first.calls[1][2].body, /swiftpeek doctor --json/);
  const comment = { id: 9, user: { type: "Bot" }, body: first.calls[1][2].body };

  // Edited, still missing: nothing is repeated.
  const same = fake({ comments: [comment] });
  await run("edited", issue(2, ["bug", "needs-info"], `${body}\n`), same);
  assert.deepEqual(same.calls, []);

  const fixed = fake({ comments: [comment] });
  await run("edited", issue(2, ["bug", "needs-info"], form({ [DOCTOR]: REPORT })), fixed);
  assert.deepEqual(fixed.calls, [["DELETE", "/issues/2/labels/needs-info"], ["DELETE", "/issues/comments/9"]]);
});

test("a support request says what is known and points to related ones", () => {
  const ask = (n, api) => issue(n, ["api-coverage"], form({ API: api }));
  const open = [ask(3, "Map(position:)"), ask(4, "Map"), ask(5, ".sheet(item:)"), { ...ask(6, "Map"), pull_request: {} }];
  const { comment, needsInfo } = triage(ask(3, "Map(position:)"), { known, open });
  assert.equal(needsInfo, false);
  assert.match(comment, /stub of `MapKit`/);
  assert.match(comment, /same thing: #4\./);
  assert.equal(triage(ask(7, ".brandNewThing()"), { known, open }).comment, "");
});

test("issue text never reaches a comment", () => {
  const hostile = "@everyone <img src=x> $(rm -rf /) [x](https://evil.example) `Nope` .fooBar(`@team`)";
  const all = form({ API: hostile, "Symbol name": hostile, Device: `iPhone ${hostile}`, "What happened, and what did you expect?": hostile, [DOCTOR]: hostile });
  const { comment } = triage(issue(8, ["bug", "api-coverage", "symbols", "devices"], all), { known, open: [] });
  for (const word of ["everyone", "img", "rm -rf", "evil", "Nope", "fooBar", "team"]) assert.ok(!comment.includes(word), word);
  for (const body of [null, undefined, "", "### ", "plain text"]) {
    assert.equal(typeof triage(issue(9, ["bug"], body), { known }).comment, "string");
  }
});

test("labels are updated, or created when missing", async () => {
  const requests = [];
  const fetch = async (url, { method, body }) => {
    requests.push([method, url.replace("https://api.github.com/repos/o/r", ""), JSON.parse(body)]);
    const missing = method === "PATCH" && url.endsWith("area%3A%20mcp");
    return { ok: !missing, status: missing ? 404 : 200, json: async () => ({}) };
  };
  await syncLabels(
    [{ name: "bug", color: "d73a4a", description: "B" }, { name: "area: mcp", color: "c5def5", description: "M" }],
    github("o/r", "t", fetch),
  );
  assert.deepEqual(requests.map((r) => r.slice(0, 2)), [["PATCH", "/labels/bug"], ["PATCH", "/labels/area%3A%20mcp"], ["POST", "/labels"]]);
});
