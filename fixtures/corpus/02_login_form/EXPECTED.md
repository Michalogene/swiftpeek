# Corpus 02 — Login form

## Look
- Top: a tint-colored `lock.shield.fill` symbol (56 pt), "Welcome back" (large title, bold),
  "Sign in to continue" (secondary).
- Two fields on rounded (10 pt) quaternary fills: "Email" and a secure "Password".
- "Remember me" toggle, on.
- A full-width large prominent "Sign In" button, disabled until the email contains "@" and the
  password has 8+ characters; a "Forgot password?" footnote link below.
- 24 pt horizontal padding; content top-aligned (trailing `Spacer`).

## Behaviour
- Typing in "Email" then submitting moves focus to "Password" (`@FocusState`).
- The password is shown as bullets.
- Valid input + "Sign In" → the button shows a spinner (`ProgressView`).
- Submitting the password field with invalid input shows a red footnote error.

## APIs
`@FocusState` with an enum, `TextField`/`SecureField`, text input traits (accepted and ignored
visually), `.submitLabel`, `.onSubmit`, `.background(_:in:)`, hierarchical styles
(`.quaternary`, `.tint`), `if let` shorthand in a builder, `Group`, `ProgressView`,
`.controlSize(.large)`.
