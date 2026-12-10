# Corpus 08 — Product grid

## Look
- Large title "Gear"; a two-column adaptive grid (two columns of ≥ 150 pt fit on both devices),
  16 pt spacing.
- Each cell: a square tile with 16 pt continuous corners filled with the product color's
  `.gradient`, a white symbol in the centre, a heart at the top-trailing corner (filled for "Day
  Pack"); below, the name (subheadline semibold, one line) and the price formatted as USD
  ("$129.00", "$89.50", …) in secondary.

## Behaviour
- Tapping a heart toggles it (Set insert/remove).

## APIs
`LazyVGrid` + `GridItem(.adaptive(minimum:), spacing:)` (Stage 12; placeholder-free layout
expected only after it), `Decimal` literals, `Text(_:format: .currency(code:))`, `Color.gradient`,
`.aspectRatio(1, contentMode: .fit)`, `.overlay(alignment:)`, `Set` literal and methods.
