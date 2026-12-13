# Corpus 24 — Expense tracker

## Look
- Large title "Expenses", a `+` toolbar button, an inset-grouped list: a "This month" row with
  the total "$145.99" (title2, semibold), then one section per category that has expenses:
  "FOOD" (Groceries $54.20, Coffee $3.80), "TRANSPORT" (Metro pass $75.00), "HOME" (Light
  bulbs $12.99). Each row starts with the category symbol in white on a 30 pt rounded tile
  (orange, blue, green).

## Behaviour
- `+` presents a sheet "New Expense" (inline title, Cancel / Save, Save disabled while the title
  is empty) with Title, Amount and a Category picker; Save appends the expense to its section and
  updates the total, then dismisses.

## APIs
`@Observable` class store in `@State`, methods with argument labels, `filter`, `reduce`,
`removeAll(where:)`, `IndexSet.map`, `ForEach` with a `let` inside a view builder, `Section(_:)`,
`onDelete`, `background(_:in:)`, `Text(_:format: .currency(code:))`, `Button(_:systemImage:)`,
`ToolbarItem` placements, `sheet(isPresented:)`, closures passed to a child view,
`@Environment(\.dismiss)`, `TextField(_:value:format:)`, `Picker` with `Label` rows and `tag`.
