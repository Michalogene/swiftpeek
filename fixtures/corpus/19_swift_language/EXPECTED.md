# Corpus 19 — Swift language features

Exercises the interpreter rather than the layout engine.

## Look
- Large title "Orders (6)"; a "Delivered only" toggle row.
- Rows sorted by descending id (106 → 101): a label "#106" with the shipment symbol, item count
  trailing ("1 item", "6 items", "0 items"), the summary line, an optional italic quoted note,
  and the sorted item names in tertiary caption.
- Summaries: 106 "Returned", 105 "Returned: Wrong size", 104 "Delivered 3 days ago",
  103 "Delivered today", 102 "Shipped with UPS (1Z999A…)", 101 "Waiting to ship".
- Last section: "No description" (protocol extension default).

## Behaviour
- Toggling "Delivered only" (animated binding) leaves 104 and 103; title "Orders (2)".

## APIs
Protocol + extension default implementation, enum with associated values (labelled), `switch`
with `case let`, `where` clauses, optional patterns (`reason?`, `nil`), `if case`, `guard`,
dictionaries (`values`, `keys.sorted()`, `[:]`), `reduce(0, +)` with an operator function,
`prefix`, nested interpolation with ternaries, `Binding.animation()`, `#Preview` with a name and
`traits:`.
