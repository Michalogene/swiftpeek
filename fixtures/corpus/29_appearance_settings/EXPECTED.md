# Corpus 29 — Appearance settings

Two previews: "Light" and "Dark" (`preferredColorScheme(.dark)`).

## Look
- Large title "Appearance"; a form: "THEME" with a segmented picker System / Light / Dark
  (System selected) and the footer "Currently showing the light appearance." ("dark" in the
  Dark preview); "ACCENT COLOR" with five 30 pt swatches (blue selected, with a white
  checkmark and a faint ring); "TEXT" with a slider between `textformat.size.smaller` and
  `textformat.size.larger`, a sample sentence in the accent color at 17 pt, and a "Bold Text"
  toggle.

## Behaviour
- Tapping a swatch selects it (checkmark, ring) and recolors the sample; the slider scales the
  sample text (0.8–1.4 in steps of 0.1); "Bold Text" makes it bold. Values are `@AppStorage`.

## APIs
`@AppStorage` with `String`, `Double`, `Int`, `Bool` defaults, `@Environment(\.colorScheme)`,
segmented `Picker` with `String` tags, `overlay { if … }`, `stroke` on a padded overlay,
`onTapGesture`, `Slider(value:in:step:)`, `Font.system(size:weight:)`, named `#Preview`s,
`preferredColorScheme`.
