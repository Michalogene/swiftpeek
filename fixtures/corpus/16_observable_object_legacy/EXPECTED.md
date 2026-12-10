# Corpus 16 — Legacy `ObservableObject` / `PreviewProvider`

Pre-iOS 17 style code, still very common in real projects.

## Previews
`PreviewProvider` with a `Group` of two previews: the default one and "Dark" (forced dark). The
index lists both (Stage 2).

## Look
- Large title "Account" (`navigationBarTitle`, deprecated but supported), grouped form.
- "PROFILE": two fields pre-filled "Morgan", "morgan@example.com".
- A toggle "Product news by email" (off) with the footer "Saved 0 time(s)."
- "Save" (tint) and a red "Sign Out".

## Behaviour
- "Save" increments the footer counter; clearing the name disables "Save".
- "Sign Out" mutates the environment object and shows a "Signed out" row.

## APIs
`ObservableObject`, `@Published` (incl. `private(set)`), `@StateObject`, `@EnvironmentObject` +
`.environmentObject`, `$model.property` bindings, `NavigationView` +
`.navigationViewStyle(StackNavigationViewStyle())`, `Section(header:footer:)`,
`.foregroundColor`, `PreviewProvider`, `.previewDisplayName`, `import Combine`.
