# Corpus 23 — Sign-up form with live validation

## Look
- Large title "Sign Up"; a grouped form: "PROFILE" (Full name, Email fields), "SECURITY"
  (a secure Password field, footer "Use 8 or more characters with a digit and a capital
  letter."), a terms toggle (off) and a centered "Create Account" button, disabled (grey).

## Behaviour
- Typing a password shows the unmet rules in red under it ("• At least 8 characters"…); a
  password like "Secret123" shows a green "Strong password" label with `checkmark.shield`.
- With a name, a valid email, a strong password and the toggle on, the button turns blue;
  tapping it adds a "Welcome, <name>!" section.

## APIs
`Form`, `Section(_:)`, `Section { } header: { } footer: { }`, `TextField`, `SecureField`,
text-input modifiers (`textContentType`, `keyboardType`, `textInputAutocapitalization`,
`autocorrectionDisabled`, no visual effect), `Toggle`, `disabled`, computed validation with
`contains(where:)`, `trimmingCharacters(in:)`, `hasPrefix`, `lowercased()`, `ForEach(id: \.self)`.
