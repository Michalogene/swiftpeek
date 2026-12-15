# Corpus 30 — Gesture board

Gestures driven by the session's touches (Stage 12b).

## Look
- Large title "Board"; an indigo 220×140 card with rounded corners and "Drag me" in white;
  three 72 pt stickers (green `leaf.fill`, `sun.max.fill`, `star.fill` at 32 pt) on light gray
  rounded squares; "Drag the card or tap a
  sticker" (callout, secondary).

## Behaviour
- Dragging the card moves it with the finger, turns it orange with "Moving…" (`@GestureState`)
  and, on release, snaps it back: "Swiped right" / "Swiped left" beyond 100 pt, else
  "Dropped at dx, dy".
- Double-tapping a sticker toggles its yellow favorite background ("Favorited sun.max.fill").
- Pressing a sticker for 0.8 s removes it ("Removed a sticker"); the status is red while the
  finger is down (`onPressingChanged`).

## APIs
`DragGesture` with `updating` / `onChanged` / `onEnded`, `@GestureState`, `onTapGesture(count:)`,
`onLongPressGesture(minimumDuration:perform:onPressingChanged:)`, `ForEach($items)` bindings,
`removeAll(where:)`, `background(_:in:)`, `abs`.
