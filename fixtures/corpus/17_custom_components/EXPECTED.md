# Corpus 17 — Custom components

## Look
- Grouped background. Three white (dark: system background) cards with continuous corners and a
  soft shadow.
- "This week" (calendar label, headline): three stat columns "12,480" Steps (blue), "7" Workouts
  (orange), "42" Minutes (green).
- "Actions": a blue capsule "Tapped 0×" and a red capsule "Reset", both white semibold text.
- A smaller card (8 pt corners) with "Plain text in a card".

## Behaviour
- "Tapped N×" increments; "Reset" sets 0. Pressed capsules dim and shrink slightly.

## APIs
`ViewModifier` + `modifier(_:)`, `extension View` helper with default argument, custom
`ButtonStyle` (`configuration.label`, `isPressed`), static member on a constrained protocol
extension (`.pill`), generic view with `@ViewBuilder` stored content, `CGFloat`,
`Text(_:format: .number)` grouping separators.
