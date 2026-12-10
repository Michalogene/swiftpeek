# Corpus 11 — Searchable list

## Look
- Large title "Countries" with a search field "Country or capital" below it.
- Eight rows: a flag emoji (built from regional indicator scalars), name (headline), capital
  (subheadline secondary), and the population right-aligned ("216.4 M", monospaced digits).

## Behaviour
- Typing "lis" filters to Portugal (matches the capital "Lisbon", case-insensitive).
- Typing "zzz" shows the system "No Results for “zzz”" unavailable view over the empty list.

## APIs
Computed `id`, `unicodeScalars` + `compactMap` + `UnicodeScalar(UInt32)`, `joined()`, numeric
literals with `_`, `guard` in a computed property, `localizedCaseInsensitiveContains`,
`List(data)`, string interpolation with `specifier:`, `.searchable(text:prompt:)`,
`ContentUnavailableView.search(text:)`, `.overlay { if … }`.
