# Corpus 32 — Sales charts

Swift Charts beyond bars (Stage 12b): series, legends, horizontal bars, rules, a donut, areas
and chart modifiers.

## Look
- Large title "Sales".
- "Revenue (k€)": two lines with point symbols over Jan…Jun, Lyon in orange and Paris in indigo
  (`chartForegroundStyleScale`), y labels 0…30 every 10, legend "● Lyon ● Paris" below.
- "Units by category": four horizontal bars from the top Coffee (420), Tea (180), Pastries
  (260), Juice (90), 6 pt corners, category labels on the trailing side, no x axis, and a red
  2 pt vertical rule at 300.
- "Share": a donut (inner radius 60 %) clockwise from the top in blue, green, orange, purple,
  separated by 2 pt gaps, with a legend below.
- An area chart of Paris revenue in translucent teal, a gray rule at 20, a fixed 0…30 y scale
  with its labels on the leading side.

## Diagnostics
- `import.partial` info for `Charts` (line 2).

## APIs
`Chart(data) { }` and `Chart { ForEach }`, `LineMark`, `PointMark`, `BarMark(x:y:)` with
categories on y, `RuleMark(x:)` / `RuleMark(y:)`, `SectorMark(angle:innerRadius:angularInset:)`,
`AreaMark`, `.value`, `foregroundStyle(by:)`, `symbol(by:)`, `cornerRadius`,
`lineStyle(StrokeStyle(lineWidth:))`, `chartForegroundStyleScale`, `chartXAxis(.hidden)`,
`chartYScale(domain:)`, `chartYAxis { AxisMarks(position: .leading) }`, a closure-initialized
`static let`, `enumerated()`, `filter`.
