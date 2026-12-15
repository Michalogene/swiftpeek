# Corpus 31 — Animated settings

Animations and transitions shown in their final state (Stage 12b, ADR-0018).

## Look
- Large title "Plan"; a gray capsule segmented control Free / Plus / Pro with a blue pill
  behind "Plus" (white text); "Hide details" with a chevron; "Plus includes 5 devices.";
  a bell, "3 new" and a bordered "Add" button; a sync icon, "Up to date" and a switch (off);
  a pink "NEW" capsule badge at its first phase (scale 1).

## Behaviour
- Tapping a plan moves the pill to it at once (`withAnimation` ends in its final state) and
  updates the summary; "Hide details" removes the summary (no transition frame is drawn).
- "Add" increments the count ("4 new"); the bounce and numeric transition change nothing on a
  still frame. Turning on the switch shows "Syncing…" with the icon at its final rotation.

## APIs
`@Namespace`, `matchedGeometryEffect` inside a conditional `background`, `withAnimation` with
`.spring(response:dampingFraction:)` / `.easeInOut(duration:)`, `.transition(.move(edge:)
.combined(with: .opacity))`, `contentTransition(.numericText())`, `.animation(_:value:)` with
`.linear(duration:).repeatForever(autoreverses:)`, `symbolEffect(_:value:)`,
`rotationEffect`, `phaseAnimator`, `contentShape`, a `CaseIterable` enum.
