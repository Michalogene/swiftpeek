# Corpus 28 — Order tracking timeline

## Look
- Inline title "Tracking"; "Order #A-20481" (headline), "Arriving Thursday" (large title,
  bold), an indigo progress bar at 50 %.
- A vertical timeline of five stages: 32 pt circles with symbols (cart, shipping box,
  airplane, truck box, seal), indigo with white symbols up to the current stage ("Shipped",
  bold, with "Updated 2 h ago"), light grey after; 3 pt connectors between circles, indigo
  between reached stages.
- At the bottom: "Previous" (plain) on the left, "Advance" (indigo, bordered prominent) on the
  right.

## Behaviour
- "Advance" / "Previous" move the current stage and the progress bar; each is disabled at its
  end ("Delivered" / "Order placed").

## APIs
`Int` raw-value enum with `CaseIterable`, `init?(rawValue:)`, `if let`, `let` in a view builder,
`ProgressView(value:)`, `tint`, `Color(.systemGray5)`, `fontWeight` with a ternary,
`.buttonStyle(.borderedProminent)`, `disabled`, `Spacer` in a `VStack`.
