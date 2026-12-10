import SwiftUI
import Charts

struct DailySales: Identifiable {
    let id: Int
    let day: String
    let amount: Double
}

struct DashboardView: View {
    private let sales: [DailySales] = [
        DailySales(id: 1, day: "Mon", amount: 1_240),
        DailySales(id: 2, day: "Tue", amount: 980),
        DailySales(id: 3, day: "Wed", amount: 1_530),
        DailySales(id: 4, day: "Thu", amount: 1_310),
        DailySales(id: 5, day: "Fri", amount: 2_040),
        DailySales(id: 6, day: "Sat", amount: 2_380),
        DailySales(id: 7, day: "Sun", amount: 1_760),
    ]
    private let goal = 12_000.0

    private var total: Double { sales.map(\.amount).reduce(0, +) }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    HStack(spacing: 16) {
                        Gauge(value: min(total / goal, 1)) {
                            Text("Goal")
                        } currentValueLabel: {
                            Text(total / goal, format: .percent.precision(.fractionLength(0)))
                        }
                        .gaugeStyle(.accessoryCircularCapacity)
                        .tint(.green)

                        VStack(alignment: .leading) {
                            Text("This week")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                            Text(total, format: .currency(code: "USD").precision(.fractionLength(0)))
                                .font(.largeTitle.bold())
                        }
                    }

                    Chart(sales) { entry in
                        BarMark(
                            x: .value("Day", entry.day),
                            y: .value("Sales", entry.amount)
                        )
                        .foregroundStyle(entry.amount >= 2_000 ? Color.green : Color.blue)
                        .cornerRadius(4)
                    }
                    .frame(height: 220)

                    ProgressView(value: 0.72) {
                        Text("Inventory synced")
                    } currentValueLabel: {
                        Text("72 %")
                    }
                }
                .padding()
            }
            .navigationTitle("Dashboard")
        }
    }
}

#Preview {
    DashboardView()
}
