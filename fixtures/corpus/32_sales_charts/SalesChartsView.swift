import SwiftUI
import Charts

struct MonthlySales: Identifiable {
    let id = UUID()
    let month: String
    let store: String
    let revenue: Double
}

struct CategoryShare: Identifiable {
    let id = UUID()
    let name: String
    let units: Int
}

enum SalesData {
    static let monthly: [MonthlySales] = {
        let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]
        let lyon = [12.0, 14.5, 13.2, 17.8, 19.4, 22.1]
        let paris = [18.0, 17.2, 20.5, 21.0, 24.8, 26.3]
        var rows: [MonthlySales] = []
        for (i, month) in months.enumerated() {
            rows.append(MonthlySales(month: month, store: "Lyon", revenue: lyon[i]))
            rows.append(MonthlySales(month: month, store: "Paris", revenue: paris[i]))
        }
        return rows
    }()

    static let categories: [CategoryShare] = [
        CategoryShare(name: "Coffee", units: 420),
        CategoryShare(name: "Tea", units: 180),
        CategoryShare(name: "Pastries", units: 260),
        CategoryShare(name: "Juice", units: 90),
    ]
}

struct SalesChartsView: View {
    private let target = 20.0

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    Text("Revenue (k€)")
                        .font(.headline)
                    Chart(SalesData.monthly) { row in
                        LineMark(
                            x: .value("Month", row.month),
                            y: .value("Revenue", row.revenue)
                        )
                        .foregroundStyle(by: .value("Store", row.store))
                        .symbol(by: .value("Store", row.store))
                        PointMark(
                            x: .value("Month", row.month),
                            y: .value("Revenue", row.revenue)
                        )
                        .foregroundStyle(by: .value("Store", row.store))
                    }
                    .chartForegroundStyleScale(["Lyon": Color.orange, "Paris": Color.indigo])
                    .frame(height: 200)

                    Text("Units by category")
                        .font(.headline)
                    Chart {
                        ForEach(SalesData.categories) { item in
                            BarMark(
                                x: .value("Units", item.units),
                                y: .value("Category", item.name)
                            )
                            .cornerRadius(6)
                        }
                        RuleMark(x: .value("Goal", 300))
                            .foregroundStyle(.red)
                            .lineStyle(StrokeStyle(lineWidth: 2))
                    }
                    .chartXAxis(.hidden)
                    .frame(height: 160)

                    Text("Share")
                        .font(.headline)
                    Chart(SalesData.categories) { item in
                        SectorMark(
                            angle: .value("Units", item.units),
                            innerRadius: .ratio(0.6),
                            angularInset: 2
                        )
                        .foregroundStyle(by: .value("Category", item.name))
                    }
                    .frame(height: 180)

                    Chart(SalesData.monthly.filter { $0.store == "Paris" }) { row in
                        AreaMark(
                            x: .value("Month", row.month),
                            y: .value("Revenue", row.revenue)
                        )
                        .foregroundStyle(.teal.opacity(0.4))
                        RuleMark(y: .value("Target", target))
                            .foregroundStyle(.secondary)
                    }
                    .chartYScale(domain: 0...30)
                    .chartYAxis {
                        AxisMarks(position: .leading)
                    }
                    .frame(height: 140)
                }
                .padding()
            }
            .navigationTitle("Sales")
        }
    }
}

#Preview {
    SalesChartsView()
}
