# Corpus 33 — Async feed

Structured concurrency on the virtual clock (Stage 12b).

## Look
- Large title "Feed"; an inset grouped list with the header "6 POSTS" and six rows (author in
  headline, "Post n from page p" in secondary) once `.task` settles; a spinner overlay only
  while the list is empty.

## Behaviour
- `.task` loads two pages concurrently with `async let` (`Task.sleep` 300 ms and 600 ms on the
  virtual clock); the screen settles with all six posts.
- Pulling the list down at its top runs `.refreshable`: after 400 ms a "Nora — Fresh post #1"
  row is inserted first and the header reads "7 POSTS · REFRESHED 1×".

## APIs
`@Observable` + `@MainActor` model, `async let`, `await [a, b]`, `Task.sleep(for:)` and
`Task.sleep(nanoseconds:)`, `try?`, `flatMap`, `.task`, `.refreshable`, `Section(header:)`,
`overlay { if … }`, `ProgressView()`.
