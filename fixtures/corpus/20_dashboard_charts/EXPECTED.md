# Corpus 20 — Dashboard with Swift Charts

Uses `import Charts`: placeholders in v0.1, basic static charts since Stage 12b.

## Look
- Large title "Dashboard".
- A green circular capacity gauge labelled "Goal" with "94%" inside (11,240 / 12,000), next to
  "This week" (secondary) and "$11,240" (large title bold).
- A 220 pt high bar chart: seven bars Mon…Sun, green for ≥ 2,000 (Fri, Sat), blue otherwise,
  4 pt corners; y labels 0…2,500 every 500 on the trailing side with horizontal grid lines,
  day labels under the bars (v0.1 drew a "Chart" placeholder).
- A linear progress bar at 72 % with "Inventory synced" and "72 %".

## Diagnostics
- `import.partial` info for `Charts` (line 2) since Stage 12b (v0.1: `import.unsupported`
  warning and a `runtime.stubbed` placeholder for `Chart`).

## APIs
`Gauge` with `currentValueLabel` + `.gaugeStyle(.accessoryCircularCapacity)`, percent and
currency format styles with `.precision(.fractionLength(0))`, `min`, `Chart`/`BarMark`/`.value`,
`ProgressView(value:label:currentValueLabel:)`.
