import Charts
import SwiftUI

/// Axis values and labels, annotations, curves.
struct ProbeCharts: View {
    private let pace = [350, 342, 361, 338, 330, 345, 352, 341, 336, 329]

    var body: some View {
        VStack(spacing: 12) {
            Chart {
                ForEach(pace.indices, id: \.self) { i in
                    BarMark(x: .value("Split", i + 1), y: .value("Pace", pace[i]))
                }
                RuleMark(y: .value("Average", 342))
                    .lineStyle(StrokeStyle(lineWidth: 1, dash: [4, 3]))
                    .annotation(position: .top, alignment: .trailing) {
                        Text("avg 5:42").font(.caption2)
                    }
            }
            .chartYScale(domain: 300...380)
            .chartXAxis { AxisMarks(values: Array(1...10)) }
            .chartYAxis {
                AxisMarks(values: .stride(by: 20)) { value in
                    AxisGridLine()
                    AxisValueLabel {
                        if let s = value.as(Int.self) {
                            Text("\(s / 60):\(s % 60 < 10 ? "0" : "")\(s % 60)")
                        }
                    }
                }
            }
            .frame(height: 170)
            Chart(0..<24, id: \.self) { h in
                AreaMark(x: .value("Hour", h), y: .value("kW", max(0, 5 - abs(Double(h) - 12) * 0.8)))
                    .interpolationMethod(.catmullRom)
                    .foregroundStyle(.orange.opacity(0.4))
                LineMark(x: .value("Hour", h), y: .value("Use", Double((h * 7) % 5)))
                    .interpolationMethod(.catmullRom)
            }
            .chartXAxis {
                AxisMarks(values: [0, 6, 12, 18]) { value in
                    AxisGridLine()
                    AxisTick()
                    AxisValueLabel { Text("\(value.as(Int.self) ?? 0)h") }
                }
            }
            .chartYAxisLabel("kWh")
            .chartXAxisLabel("Hour")
            .frame(height: 170)
            Chart {
                BarMark(x: .value("Day", "Mon"), y: .value("V", 3))
                    .annotation(position: .top) { Text("3").font(.caption) }
                BarMark(x: .value("Day", "Tue"), y: .value("V", 5))
                    .annotation(position: .overlay) { Text("5").foregroundStyle(.white) }
                BarMark(x: .value("Day", "Wed"), y: .value("V", 4))
            }
            .chartYAxis { AxisMarks(position: .leading) }
            .frame(height: 150)
            Chart {
                BarMark(x: .value("V", 3), y: .value("Day", "Mon"))
                    .annotation(position: .trailing) { Text("3").font(.caption) }
                BarMark(x: .value("V", 5), y: .value("Day", "Tuesday"))
            }
            .frame(height: 100)
        }
        .padding()
    }
}

#Preview {
    ProbeCharts()
}
