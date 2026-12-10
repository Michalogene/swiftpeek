# Corpus 12 — Alerts, menus and confirmation dialogs

## Look
- Inline title "Document"; trailing toolbar group: share icon and `ellipsis.circle` menu.
- Body: "Quarterly Report" (title bold), "Last edited Tuesday" (secondary), then a wrapped
  paragraph (the sentence repeated six times).

## Behaviour
- Share → alert "Sharing Unavailable" with a message and "OK".
- Menu → "Rename" (pencil) and red "Delete" (trash).
- Rename → alert with a text field pre-filled with the title, "Cancel" and "Rename"; renaming
  updates the heading.
- Delete → action sheet titled "Delete “Quarterly Report”?" with a message, a red "Delete" and
  "Cancel"; confirming replaces the content with a "Document Deleted" unavailable view.

## APIs
`Group` with `if/else`, `ContentUnavailableView(_:systemImage:description:)`,
`String(repeating:count:)`, `ToolbarItemGroup`, `Menu` with label, `Button(role:)`,
`.alert(_:isPresented:actions:)` with a `TextField`, `.alert(…, message:)`,
`.confirmationDialog(_:isPresented:titleVisibility:actions:message:)`, curly quotes in strings.
