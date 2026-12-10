# Corpus 14 — Agenda grouped by day

Dates are deterministic: the base date is 2026-01-01 00:00 UTC, the time zone UTC and the locale
`en_US` (ARCHITECTURE §4.3).

## Look
- Large title "Agenda"; two sections with headers "Thursday, January 1" and "Friday, January 2"
  (uppercased by the list style).
- Each row: a 4 pt colored bar (blue work, purple personal, green health), the title (headline),
  "9:00 AM · 15 min" (subheadline), and when present a `mappin.and.ellipse` label with the
  location (caption secondary). "Lunch with Priya" has no location row.

## Behaviour
Static.

## APIs
Nested enum with computed `Color`, `Date(timeIntervalSince1970:)`, `addingTimeInterval`,
`Calendar.current.startOfDay`, `Dictionary(grouping:by:)`, `keys.sorted()`, tuples with labels,
`ForEach(_:id: \.day)`, `Date.formatted(.dateTime.weekday(.wide).month().day())`,
`Text(_:style: .time)`, `Text + Text` concatenation, `if let` shorthand.
