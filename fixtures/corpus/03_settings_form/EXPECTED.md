# Corpus 03 — Settings form

## Look
- Large title "Settings"; an inset-grouped `Form`.
- First section: gray `person.crop.circle.fill` avatar (52 pt), "Taylor" (title3 semibold) and a
  secondary footnote.
- "NOTIFICATIONS": two switches; "Sounds" is off and dimmed only when notifications are off.
- "DISPLAY": "Appearance" picker row showing "System" with up/down chevrons (menu style);
  "Text Size … 17 pt" with a slider below; footer text in footnote secondary.
- "STORAGE": stepper row "Keep 3 backups" with −/+ control, a "Manage Storage" disclosure row,
  "Used 12.4 GB of 50 GB" (value trailing, secondary).
- Last section: a centred red "Sign Out".

## Behaviour
- Toggles flip; turning notifications off disables "Sounds".
- The picker opens a menu with System / Light / Dark.
- The stepper clamps to 1…10; the slider moves in 1 pt steps and updates the label.
- "Manage Storage" pushes a screen titled "Storage".

## APIs
`Form`, `Section` (title, header/footer closures), `Toggle`, `Picker` + `ForEach` + `.tag`,
`CaseIterable` enum with raw values, `LabeledContent`, `Slider(in:step:)`, `Stepper(value:in:)`,
`NavigationLink(_:destination:)` with trailing closure, `@AppStorage`, `Button(role:)`.
