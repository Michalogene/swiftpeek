import Charts
import SwiftUI

/// Widths and corners of bars on numbers, dates and categories; label places of the axes.
struct ProbeBars: View {
    private let start = Calendar.current.startOfDay(for: Date(timeIntervalSince1970: 1_750_000_000))

    var body: some View {
        VStack(spacing: 10) {
            HStack {
                Chart(1..<6, id: \.self) { i in
                    BarMark(x: .value("x", i), y: .value("y", i), width: .ratio(0.7))
                }
                Chart(1..<6, id: \.self) { i in
                    BarMark(x: .value("x", i), yStart: .value("a", 1), yEnd: .value("b", i + 1))
                }
                Chart(1..<6, id: \.self) { i in
                    BarMark(x: .value("x", i), y: .value("y", i), width: .fixed(12))
                        .cornerRadius(4)
                }
            }
            .frame(height: 110)
            HStack {
                Chart(0..<7, id: \.self) { i in
                    BarMark(
                        x: .value("day", start.addingTimeInterval(Double(i) * 86_400), unit: .day),
                        y: .value("y", i + 2)
                    )
                }
                Chart(0..<7, id: \.self) { i in
                    BarMark(
                        x: .value("day", start.addingTimeInterval(Double(i) * 86_400)),
                        y: .value("y", i + 2)
                    )
                }
            }
            .frame(height: 130)
            Chart(0..<5, id: \.self) { i in
                BarMark(x: .value("v", i + 1), y: .value("name", "Row \(i)"))
                    .foregroundStyle(by: .value("kind", i % 2 == 0 ? "Even" : "Odd"))
            }
            .frame(height: 190)
            HStack {
                Chart(0..<4, id: \.self) { i in
                    BarMark(x: .value("name", "C\(i)"), y: .value("v", i + 1), width: .ratio(0.5))
                    PointMark(x: .value("name", "C\(i)"), y: .value("v", i + 1))
                        .foregroundStyle(.red)
                }
                .chartXAxis { AxisMarks { _ in AxisValueLabel() } }
                Chart(0..<5, id: \.self) { i in
                    LineMark(x: .value("n", i * 10), y: .value("v", 100 + i * i))
                        .symbol(.circle)
                }
            }
            .frame(height: 130)
        }
        .padding()
    }
}

#Preview {
    ProbeBars()
}
