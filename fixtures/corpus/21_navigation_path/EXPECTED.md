# Corpus 21 — Navigation path, value links and item sheets

## Look
- Large title "Recipes"; three rows "Shakshuka 30 min", "Miso Soup 15 min", "Pesto Pasta 20 min"
  (value trailing, secondary) with disclosure chevrons.

## Behaviour
1. Tapping "Miso Soup" pushes `Route.recipe` → title "Miso Soup", an "Edit" toolbar button and an
   "INGREDIENTS" section with four links. A "Home" button appears in the root toolbar logic
   (path not empty).
2. Tapping "Tofu" pushes `Route.ingredient` → "All recipes with Tofu", title "Tofu".
3. "Home" (`path.removeAll()`) pops to the root in one step.
4. "Edit" presents a sheet (`sheet(item:)`) titled "Edit Miso Soup" with a stepper "15 minutes"
   (step 5, 5…180) initialised through `State(initialValue:)`; "Done" dismisses it.

## APIs
`NavigationStack(path:)` with an enum route, `NavigationLink(value:)`,
`.navigationDestination(for:)` with a `switch` in a view builder, `.sheet(item:)`, custom `init`
assigning `_minutes = State(initialValue:)`, `ForEach(_:id: \.self)`, `NavigationLink(_:value:)`,
`.toolbar` with `if` content, `Stepper(step:)`.
