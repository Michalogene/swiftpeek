import SwiftUI

/// Dates, durations, slanted and special font designs.
struct ProbeTexts: View {
    private let now = Date()
    private let duration: Duration = .seconds(5 * 3600 + 25 * 60 + 12)
    @State private var rate: Decimal = 95
    @State private var total = 1800.5

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 6) {
                Group {
                    Text(now.addingTimeInterval(5700), style: .relative)
                    Text(now.addingTimeInterval(-5700), style: .relative)
                    Text(now.addingTimeInterval(5700), style: .offset)
                    Text(now.addingTimeInterval(-5700), style: .offset)
                    Text(now.addingTimeInterval(5700), style: .timer)
                    Text(now.addingTimeInterval(200_000), style: .relative)
                    Text(now.addingTimeInterval(42), style: .relative)
                    Text(timerInterval: now...now.addingTimeInterval(3700))
                }
                Group {
                    Text(duration.formatted(.units(allowed: [.hours, .minutes], width: .narrow)))
                    Text(duration.formatted(.units(allowed: [.hours, .minutes], width: .abbreviated)))
                    Text(duration.formatted(.units(allowed: [.hours, .minutes], width: .wide)))
                    Text(duration.formatted(.time(pattern: .hourMinute)))
                    Text(duration.formatted())
                    Text(Duration.seconds(75).formatted(.time(pattern: .minuteSecond)))
                }
                Group {
                    Text("Italic text 123").italic()
                    Text("Monospaced text 123").monospaced()
                    Text("Monospaced design").font(.system(.body, design: .monospaced))
                    Text("Serif design").font(.system(.title, design: .serif))
                    Text("Rounded design 123").font(.system(.title, design: .rounded))
                    Text("Monospaced digits 111").monospacedDigit()
                    Text("small caps Text").font(.body.smallCaps())
                    Text("kerned").kerning(3)
                    Text("struck").strikethrough(color: .red)
                }
                HStack {
                    Text("Rate")
                    TextField("Rate", value: $rate, format: .currency(code: "USD"))
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 100)
                    TextField("Total", value: $total, format: .number)
                        .textFieldStyle(.roundedBorder)
                }
                Text(rate, format: Decimal.FormatStyle.Currency(code: "EUR"))
                Text(0.256, format: .percent.precision(.fractionLength(1)))
            }
            .padding()
        }
    }
}

#Preview {
    ProbeTexts()
}
