# Using SwiftPeek with agents

Any agent that speaks the Model Context Protocol can open previews, look at them, tap through
them and read what is wrong. It works on the same windows you see.

## Connect an agent
| Agent | How |
|---|---|
| Claude Code | `swiftpeek setup claude`, or the [plugin](#the-claude-code-plugin) |
| Cursor | `swiftpeek setup cursor` |
| Codex | `swiftpeek setup codex` |
| VS Code agent mode | the [VS Code extension](../editors/vscode/README.md): nothing to configure |
| Anything else | run `swiftpeek mcp` as a stdio server ([configuration](mcp.md)) |

`setup` prints the change it makes and never replaces a different entry without `--force`. Restart
the agent afterwards, and check with `swiftpeek doctor`.

## The Claude Code plugin
The plugin adds the MCP server and the skill described below:
```text
/plugin marketplace add Michalogene/swiftpeek
/plugin install swiftpeek@swiftpeek
```
It starts `swiftpeek` from your `PATH`. Use the plugin or `swiftpeek setup claude`, not both, or
every tool is listed twice.

## The skill
[`SKILL.md`](../plugins/swiftpeek/skills/swiftpeek/SKILL.md) teaches an agent the efficient loop,
how to choose targets, what to check before calling a screen done, and how to tell a limit of the
preview from a bug in the code. It is a plain Markdown file in the Agent Skills format. Without
the plugin, copy the folder `plugins/swiftpeek/skills/swiftpeek` to the place your agent
reads skills from (Claude Code: `~/.claude/skills/`, or `.claude/skills/` in a project), or paste
its text into your agent's instructions file.

## What to ask
- *"Open ContentView.swift in SwiftPeek and compare light and dark."*
- *"Add an item called Milk and check it appears in the list."*
- *"Check this screen on the iPhone SE at a large text size and fix what breaks."*
- *"Are there HIG warnings on the settings screen?"*

The tools themselves: [reference](tools.md). Sessions, targets and errors: [MCP server](mcp.md).

## Remote agents and CI
`swiftpeek mcp --headless` serves the same tools without a window. In a script,
`swiftpeek render <file.swift> -o out.png --hig` writes a PNG and lists the diagnostics, and
`swiftpeek doctor --json` reports the state of the installation.
