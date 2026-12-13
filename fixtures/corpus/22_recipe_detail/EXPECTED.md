# Corpus 22 — Recipe detail

## Look
- A 200 pt yellow-to-orange gradient banner with rounded corners and the title "Lemon Ricotta
  Pancakes" in bold white at its bottom-left.
- A row with `clock` "25 min", `chart.bar` "Easy" and a heart button on the right.
- "Servings: 2" stepper; an "Ingredients" list (name left, grams right in monospaced digits,
  dividers): Ricotta 250 g, Flour 120 g, Milk 180 g, Sugar 30 g, Lemon zest 5 g.
- "Steps": four numbered steps, each number in a small orange-tinted circle.

## Behaviour
- The stepper scales every quantity (Servings: 4 → Ricotta 500 g, Lemon zest 10 g).
- The heart toggles between `heart` (secondary) and `heart.fill` (red).

## APIs
`ScrollView`, `ZStack(alignment:)`, `LinearGradient`, `clipShape`, `Label`, `Button` with a
custom label, `accessibilityLabel`, `Stepper(_:value:in:)`, `ForEach` over
`Array(enumerated())` with `id: \.offset`, `HStack(alignment: .firstTextBaseline)`,
`monospacedDigit`, `rounded()`, `Font.bold()`.
