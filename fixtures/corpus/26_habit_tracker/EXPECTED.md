# Corpus 26 — Habit tracker

## Look
- Large title "This Week" on the grouped background; a 120 pt mint progress ring (round caps,
  starting at the top) around "57%" (12 of 21 days done).
- Three white cards with a soft shadow: a `Label` (book, figure.walk, leaf) with the habit name,
  then seven 34 pt day circles "M T W T F S S", mint with white letters when done, light grey
  otherwise.

## Behaviour
- Tapping a day toggles it and updates the ring's percentage and arc.

## APIs
A custom view with parameters, `Circle().trim(from:to:)`, `stroke(_:style: StrokeStyle(...))`,
`rotationEffect(.degrees(-90))`, `Text(_:format: .percent.precision(.fractionLength(0)))`,
`flatMap(\.done)`, `ForEach($habits)` bindings, mutating an array element through a binding
(`habit.done[day].toggle()`), `ForEach(indices, id: \.self)`, `.buttonStyle(.plain)`,
`background(.background, in:)`, `shadow(color:radius:y:)`, `Color(.systemGroupedBackground)`.
