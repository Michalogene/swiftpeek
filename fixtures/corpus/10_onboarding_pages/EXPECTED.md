# Corpus 10 — Onboarding pages

## Look
- A "Skip" button at top trailing.
- A paged `TabView`: page 1 shows a purple `sparkles` symbol (80 pt), "Welcome" (title bold) and
  a centred secondary sentence; page dots at the bottom of the pager on a translucent capsule
  (first dot highlighted).
- A full-width large prominent "Continue" button at the bottom.

## Behaviour
- "Continue" advances the page (animated); on the last page it reads "Get Started" and "Skip"
  becomes invisible (but keeps its space).
- Horizontal drag in the pager changes page.

## APIs
`TabView(selection:)` + `.tabViewStyle(.page)` + `.indexViewStyle(.page(backgroundDisplayMode:))`,
`.tag`, `withAnimation`, closure property with a default value (`var onFinish: () -> Void = {}`),
`Button(_:action:)` with a function value.
