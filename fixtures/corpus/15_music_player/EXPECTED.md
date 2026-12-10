# Corpus 15 — Music player

## Look (forced dark)
- Indigo→black vertical gradient behind everything, including the safe areas.
- A small grabber capsule at the top.
- A square artwork tile (12 pt corners) with an angular purple/blue/teal gradient and a large
  light `music.note`, dropping a soft shadow; scaled to 85 % while paused.
- Title "Northern Lights" (title2 bold) and artist (title3, 70 % opacity); a heart button trailing.
- A white progress slider at 35 %, times "1:15" and "-2:19" below (monospaced digits).
- Transport row: backward, a 44 pt play glyph, forward; a volume slider between speaker glyphs.

## Behaviour
- Play toggles to pause and scales the artwork to 100 % with a spring (virtual clock: settles
  after the animation).
- Heart toggles; sliders update the times.

## APIs
`AngularGradient`, `.shadow(color:radius:y:)`, `.scaleEffect`, `withAnimation(.spring(duration:))`,
`.contentTransition(.symbolEffect(.replace))` (accepted, no-op in v0.1), `Slider(value:)` 0…1,
`String(format:)`, `Int(seconds.rounded())`, string concatenation, `.preferredColorScheme(.dark)`
in the preview.
