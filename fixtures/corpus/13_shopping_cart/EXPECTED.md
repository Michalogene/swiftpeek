# Corpus 13 — Shopping cart

## Look
- Large title "Cart"; inset-grouped list.
- Three lines: name, unit price as euros (caption secondary, "€14.00" in `en_US`), and a compact
  stepper with the quantity as its label ("2", "1", "3").
- "SHIPPING": inline picker with two rows, "Standard (3–5 days)" checked.
- A promo code field.
- Totals: Subtotal €124.50, Shipping €0.00, **Total €124.50** (headline).
- A centred "Checkout" row button.

## Behaviour
- Steppers change quantities and every total (bindings into array elements via `ForEach($lines)`).
- "Express" adds €9.99; promo "welcome10" shows a green "Discount −€12.45" row.
- With every quantity at 0, "Checkout" is disabled.

## APIs
Enum with `switch` expressions as implicit returns, `CaseIterable`, `reduce` with shorthand
arguments, `ForEach($array) { $element in }` bindings, `Stepper(_:value:in:)`, `.fixedSize()`,
`.pickerStyle(.inline)`, `.labelsHidden()`, `LabeledContent { }`, `-> some View` helper methods,
`.currency(code:)` formatting.
