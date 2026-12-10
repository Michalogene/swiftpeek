# Corpus 01 — Counter

The smallest interactive screen: one `@State` integer.

## Look
- Centred vertically: a large rounded bold "0" (72 pt, monospaced digits).
- Below, two square buttons: "−" bordered (disabled at 0) and "+" bordered-prominent (tint fill,
  white glyph), 16 pt apart.
- A red "Reset" button, invisible (opacity 0) while the count is 0 but still taking its space.

## Behaviour
- "+" increments, "−" decrements down to 0 (then disabled), "Reset" returns to 0.

## APIs
`@State`, `VStack`/`HStack` spacing, `Text` interpolation, `.font(.system(size:weight:design:))`,
`.monospacedDigit()`, `Image(systemName:)` (`minus`, `plus`), `Button` with label,
`.buttonStyle(.bordered | .borderedProminent)`, `role: .destructive`, `.disabled`, `.opacity`.
