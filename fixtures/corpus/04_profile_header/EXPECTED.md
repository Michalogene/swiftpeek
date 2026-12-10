# Corpus 04 — Profile header

## Look
- A 112 pt circle with an orange→pink diagonal gradient and white initials "JA"; a blue
  `checkmark.seal.fill` badge (palette white/blue) on a background-colored circle at its
  bottom-trailing corner.
- "Jordan Avery" (title2 bold), "@javery · Product designer" (subheadline secondary).
- Three equal-width stat columns (value headline, label caption secondary) on a tertiary-fill
  card with 14 pt continuous corners.
- A full-width prominent "Follow" button and a bordered envelope button, large control size.
- A centred, wrapped secondary bio paragraph.

## Behaviour
- "Follow" toggles to a gray "Following" and back.

## APIs
`ScrollView`, `ZStack(alignment:)`, `Circle().fill(LinearGradient)`, `.overlay { }`,
`.foregroundStyle(_:_:)` (palette), `.background(_:in:)` with `RoundedRectangle(style:
.continuous)`, `.fill.tertiary`, `ForEach` over `Identifiable` with `UUID()` ids (deterministic
UUIDs), `.frame(maxWidth: .infinity)`, `.tint`, `.multilineTextAlignment`.
