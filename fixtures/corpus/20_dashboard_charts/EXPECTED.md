# Corpus 20 — Dashboard with Swift Charts

Uses `import Charts`, unsupported in v0.1 (basic Charts arrive in Stage 12).

## Look
- Large title "Dashboard".
- A green circular capacity gauge labelled "Goal" with "94%" inside (11,240 / 12,000), next to
  "This week" (secondary) and "$11,240" (large title bold).
- A **220 pt high chart placeholder** ("Chart") instead of the bar chart in v0.1. From Stage 12:
  seven bars Mon…Sun, green for ≥ 2,000 (Fri, Sat), blue otherwise, 4 pt corners, axes.
- A linear progress bar at 72 % with "Inventory synced" and "72 %".

## Diagnostics (v0.1)
- `import.unsupported` warning for `Charts` (line 2).
- `view.placeholder` warning for `Chart` (line 46); `BarMark` is not reported separately.

## APIs
`Gauge` with `currentValueLabel` + `.gaugeStyle(.accessoryCircularCapacity)`, percent and
currency format styles with `.precision(.fractionLength(0))`, `min`, `Chart`/`BarMark`/`.value`,
`ProgressView(value:label:currentValueLabel:)`.
