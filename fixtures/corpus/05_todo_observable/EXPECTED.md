# Corpus 05 — Todo list with `@Observable`

## Look
- Large title "Todos", "Edit" at top leading, a "+" button at top trailing, a bottom toolbar with
  "2 remaining" (footnote secondary).
- Plain list: three rows, each with a large circle / green `checkmark.circle.fill` and the title;
  "Review pull request" is done (green check, struck-through secondary text).

## Behaviour
- Tapping a row toggles it and updates "N remaining" (observation of a computed property).
- Swiping a row reveals a red "Delete" action; "Edit" shows delete controls.
- "+" presents a medium-detent sheet "New Todo" (inline title, Cancel / Add); "Add" is disabled
  while the field is empty; adding dismisses the sheet and appends the row.

## APIs
`@Observable` class owned by `@State`, `filter`/`firstIndex(where:)`/`remove(atOffsets:)`,
`IndexSet`, `ForEach.onDelete(perform:)` with a method reference, `.swipeActions`,
`.listStyle(.plain)`, `.toolbar` placements, `EditButton`, `Button(_:systemImage:action:)`,
`.sheet(isPresented:)`, `@Environment(\.dismiss)`, `.presentationDetents`, closures as
properties, `.strikethrough`, `.imageScale`.
