# Corpus 25 — Notification settings

## Look
- Large title "Notifications"; inset-grouped list: a toggle with `bell.badge.fill` "Allow
  Notifications" (on) and the footer "You can change this later in Settings."; "ALERTS" with
  four toggles (Show Previews on, Sounds on, Badges off, Mentions Only off); "SUMMARY" with a
  "Digest" menu picker showing "Daily" and a stepper row "Quiet hours from 22:00"; a navigation
  row "Per-App Settings" with the value "3" and a chevron.

## Behaviour
- Turning "Allow Notifications" off removes the Alerts and Summary sections.
- The stepper moves the quiet hours between 18:00 and 23:00.
- "Per-App Settings" pushes an "Apps" list (Messages, Calendar, Reminders).
- "Mentions Only" is stored with `@AppStorage` (persists across reloads in the session).

## APIs
`Toggle(isOn:label:)`, `Section { } footer: { }`, conditional sections, menu `Picker` with
`tag`, `Stepper(value:in:label:)`, `LabeledContent(_:value:)`, `NavigationLink { } label: { }`,
`@AppStorage`, `.animation(_:value:)`.
