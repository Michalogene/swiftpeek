# Corpus 06 — Weather card

## Look
- Full-screen vertical blue gradient that extends under the status bar and home indicator
  (`.ignoresSafeArea()`).
- White text: "Lisbon" (large title), "21°" (96 pt thin), "Mostly Sunny", "H:24°  L:15°".
- A card with an ultra-thin material (translucent, blurred gradient behind) and 16 pt corners:
  a small "HOURLY FORECAST" label with a clock, a faint divider, and a horizontally scrolling
  row of 7 columns (hour, multicolor weather symbol, temperature). The row overflows the card
  width and is clipped.

## Behaviour
- The hourly row scrolls horizontally; no indicators.

## APIs
`ZStack`, `LinearGradient` with `Color(red:green:blue:)`, `.ignoresSafeArea()`,
`.font(.system(size:weight:))`, `Label`, `Divider().overlay`, `ScrollView(.horizontal,
showsIndicators:)`, `.symbolRenderingMode(.multicolor)`, materials (approximation in v0.1),
inherited `.foregroundStyle` from a container.
