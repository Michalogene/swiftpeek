# Corpus 09 — Chat thread

## Look
- Inline title "Sam".
- Four bubbles with 18 pt continuous corners: incoming on the left (secondary system background,
  primary text), outgoing on the right (blue, white text); each bubble leaves at least 60 pt on
  the opposite side; long text wraps. The "🥨" emoji needs the system emoji fallback (disabled in
  deterministic CI mode → `.notdef` box or a placeholder glyph).
- Bottom input bar on the `.bar` material inside the safe area: a capsule-outlined multi-line
  text field "Message" and a disabled `arrow.up.circle.fill` send button.

## Behaviour
- Typing enables send; sending appends an outgoing bubble, clears the field and scrolls to the
  bottom. The field grows up to 4 lines.

## APIs
`ScrollViewReader` + `scrollTo(_:anchor:)`, `LazyVStack`, `.id`, `.onChange(of:)` (zero-parameter
closure form), `.safeAreaInset(edge:)`, `TextField(axis: .vertical)` + `.lineLimit(1...4)`,
`Capsule().stroke`, `Color(.secondarySystemBackground)` (UIColor name), key-path `map(\.id)`,
`Spacer(minLength:)`.
