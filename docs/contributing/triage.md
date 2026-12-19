# Issue triage

Issues come in through [forms](../../.github/ISSUE_TEMPLATE). A workflow
([`triage.yml`](../../.github/workflows/triage.yml)) does the mechanical part, and people do the rest.

## What the workflow does
When an issue is opened, and again when it is edited or reopened,
[`triage.mjs`](../../.github/scripts/triage.mjs) reads the form and:
- adds **area** labels from the "Where does it happen?" answer, and `crash` when the report
  describes one (on opening only, so a label you remove stays removed);
- adds `needs-info` to a bug whose `swiftpeek doctor --json` output is missing or unreadable, and
  removes it once the issue is edited with one;
- looks the API, module or symbol of a support request up in
  [Compatibility](../compatibility.md) and [SF Symbols coverage](../symbols.md), and says what this
  version knows about it;
- points to open requests for the same API, symbol or device.

It writes at most one comment per issue, and updates that comment instead of adding another. It never
closes an issue, never removes a label it does not own (`needs-info` is the only one it removes) and
never repeats text from the issue other than a name it recognized. No issue text reaches a shell,
and nothing is sent to a third party or a language model.

## What people do
1. **Reproduce** with the attached file: `swiftpeek render <file>.swift` or the window.
2. **Confirm the kind.** A crash or a hang on any Swift input is always a bug. An API that shows a
   placeholder with a diagnostic is a support request. A drift from iOS needs a picture or a frame
   from the real thing.
3. **Reduce** it, and add the smallest file to `fixtures/` with the fix.
4. **Close duplicates** towards the issue with the best example.
5. A `needs-info` issue without an answer for a month can be closed; say that it can be reopened.

## Labels
[`labels.json`](../../.github/labels.json) is the list: name, color, description. After changing it,
run the *Triage* workflow by hand (`gh workflow run triage.yml`) to create or update the labels of the
repository. Labels that are not in the file are left alone.

| Label | Meaning |
|---|---|
| `bug`, `crash` | Something is wrong; it stops the preview or the app |
| `api-coverage` | A view, modifier or Swift construct to support |
| `symbols`, `devices` | A glyph or a device profile to add ([symbols](symbols.md), [devices](devices.md)) |
| `enhancement` | An idea for the window, the tools or the CLI |
| `area: window`, `area: mcp`, `area: cli`, `area: setup`, `area: vscode` | Where it happens |
| `needs-info` | Waiting for the reporter |
| `good first issue` | Small, with a guide to follow |

## Changing the script
It is plain Node without dependencies. `node --test ".github/scripts/*.test.mjs"` runs its tests, which replay
issues against a fake GitHub; CI runs them on every push.
