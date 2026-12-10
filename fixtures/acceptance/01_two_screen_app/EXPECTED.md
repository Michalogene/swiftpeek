# Acceptance 01 — Two-screen app

v0.1 acceptance scenario 1 (`docs/ROADMAP.md`). Two files: `ContentView.swift` (root, list) and
`DetailView.swift` (pushed screen). Default device: iPhone 16 Pro, light appearance.

## Previews
- `ContentView.swift`: one unnamed `#Preview` → `ContentView()`.
- `DetailView.swift`: `#Preview("Detail")` → `DetailView` for "Buy milk" inside a `NavigationStack`.

## Look (initial state)
- Navigation bar with a **large title "Tasks"**, inset-grouped list on the grouped background
  (light: `systemGroupedBackground` #F2F2F7, cells white; dark: black, cells #1C1C1E).
- Section header **"NEW TASK"** (uppercased, secondary color): a text field with placeholder
  "Title", then a row with an **"Add"** button in the tint color, **disabled** (dimmed) because
  the field is empty.
- Section header **"TASKS (2)"**: rows "Buy milk" and "Call Alice", each with a trailing
  disclosure chevron.
- Status bar and Dynamic Island area above the title; home indicator at the bottom.

## Behaviour (scripted through MCP)
1. `type_text {id: "titleField"}` "Walk the dog" → the field shows the text; "Add" becomes enabled.
2. `tap {id: "addButton"}` → a third row "Walk the dog" appears; header reads "TASKS (3)"; the
   field is cleared and "Add" is disabled again.
3. Typing "  " (spaces only) keeps "Add" disabled; `submit` with spaces adds nothing.
4. `tap {text: "Walk the dog"}` → push transition; the detail screen shows an **inline** title
   "Detail", a back button "< Tasks", the large text "Walk the dog", a "Done" toggle (off),
   "In progress" in secondary color, a prominent "Like" button and "0 likes".
5. `tap {id: "likeButton"}` twice → "2 likes" (and "1 like" after the first tap).
6. `tap {id: "doneToggle"}` → toggle on (green track), label "Completed" in green.
7. `navigate_back` → the list is shown again with its 3 rows; the text field is still empty.
8. Opening "Walk the dog" again shows a **fresh** detail: "0 likes", toggle off (detail state is
   owned by the pushed view and discarded when it is popped).
9. `screenshot {appearance: "both"}` at any step returns consistent light and dark frames.

## Diagnostics
None expected (no warnings, no placeholders).
