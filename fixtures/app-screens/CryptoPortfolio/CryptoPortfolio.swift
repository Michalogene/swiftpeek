import Charts
import SwiftUI

struct PricePoint: Identifiable {
    let date: Date
    let price: Double
    var id: Date { date }
}

struct Coin: Identifiable {
    let id: String
    let name: String
    let symbol: String
    let color: Color
    let holdings: Double
    let history: [Double]

    var price: Double { history.last ?? 0 }
    var change: Double { (price - history[0]) / history[0] }
    var value: Double { holdings * price }
}

enum TimeRange: String, CaseIterable {
    case day = "1D", week = "1W", month = "1M", year = "1Y", all = "All"
}

struct CryptoPortfolioView: View {
    @State private var range: TimeRange = .week
    @State private var selectedDate: Date?

    private let coins: [Coin] = [
        Coin(id: "btc", name: "Bitcoin", symbol: "bitcoinsign", color: .orange, holdings: 0.42, history: [61_200, 61_900, 60_400, 62_800, 63_500, 63_100, 64_870]),
        Coin(id: "eth", name: "Ethereum", symbol: "diamond.fill", color: .indigo, holdings: 3.8, history: [3_310, 3_290, 3_350, 3_240, 3_180, 3_205, 3_122]),
        Coin(id: "sol", name: "Solana", symbol: "sun.horizon.fill", color: .purple, holdings: 25, history: [138, 142, 149, 151, 147, 158, 163.4]),
    ]

    private var total: Double { coins.reduce(0) { $0 + $1.value } }

    private var points: [PricePoint] {
        let start = Date(timeIntervalSinceReferenceDate: 770_000_000)
        return (0..<60).map { i in
            let t = Double(i)
            let price = 38_000 + 90 * t + 1_800 * sin(t / 6) + 700 * cos(t / 2.3)
            return PricePoint(date: start.addingTimeInterval(t * 3_600 * 3), price: price)
        }
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    summary
                    chart
                    rangePicker
                    holdings
                }
                .padding(.horizontal, 20)
            }
            .navigationTitle("Portfolio")
            .navigationBarTitleDisplayMode(.inline)
            .background(.black)
        }
        .preferredColorScheme(.dark)
    }

    private var summary: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Total balance").font(.subheadline).foregroundStyle(.secondary)
            Text(total, format: .currency(code: "USD").precision(.fractionLength(2)))
                .font(.system(size: 40, weight: .bold, design: .rounded))
                .minimumScaleFactor(0.6)
                .lineLimit(1)
            HStack(spacing: 6) {
                Image(systemName: "arrow.up.right")
                Text(0.0482, format: .percent.precision(.fractionLength(2)).sign(strategy: .always()))
                Text("(\(1_842.17.formatted(.currency(code: "USD"))))")
                Text("this week").foregroundStyle(.secondary)
            }
            .font(.subheadline.weight(.medium))
            .foregroundStyle(.green)
        }
    }

    private var chart: some View {
        Chart {
            ForEach(points) { point in
                AreaMark(x: .value("Date", point.date), yStart: .value("Min", 36_000), yEnd: .value("Price", point.price))
                    .foregroundStyle(
                        .linearGradient(colors: [.green.opacity(0.4), .clear], startPoint: .top, endPoint: .bottom)
                    )
                    .interpolationMethod(.catmullRom)
                LineMark(x: .value("Date", point.date), y: .value("Price", point.price))
                    .foregroundStyle(.green)
                    .lineStyle(StrokeStyle(lineWidth: 2.5, lineCap: .round))
                    .interpolationMethod(.catmullRom)
            }
            if let last = points.last {
                PointMark(x: .value("Date", last.date), y: .value("Price", last.price))
                    .foregroundStyle(.green)
                    .symbolSize(80)
                    .annotation(position: .topLeading, spacing: 6) {
                        Text(last.price, format: .currency(code: "USD").notation(.compactName))
                            .font(.caption.bold())
                            .padding(6)
                            .background(.green.opacity(0.2), in: .rect(cornerRadius: 6))
                    }
            }
        }
        .chartYScale(domain: 36_000...46_000)
        .chartXAxis(.hidden)
        .chartYAxis {
            AxisMarks(position: .trailing, values: .automatic(desiredCount: 4)) { _ in
                AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5, dash: [3]))
                AxisValueLabel(format: .currency(code: "USD").notation(.compactName))
            }
        }
        .chartXSelection(value: $selectedDate)
        .frame(height: 220)
    }

    private var rangePicker: some View {
        HStack {
            ForEach(TimeRange.allCases, id: \.self) { item in
                Text(item.rawValue)
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(item == range ? .black : .secondary)
                    .padding(.vertical, 8)
                    .frame(maxWidth: .infinity)
                    .background(item == range ? .green : .clear, in: .capsule)
                    .contentShape(.capsule)
                    .onTapGesture { withAnimation { range = item } }
            }
        }
        .padding(4)
        .background(.white.opacity(0.08), in: .capsule)
    }

    private var holdings: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Holdings").font(.title3.bold())
            ForEach(coins) { coin in
                HStack(spacing: 12) {
                    Image(systemName: coin.symbol)
                        .font(.headline)
                        .foregroundStyle(.white)
                        .frame(width: 42, height: 42)
                        .background(coin.color.gradient, in: .circle)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(coin.name).font(.headline)
                        Text("\(coin.holdings.formatted()) \(coin.id.uppercased())")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Sparkline(values: coin.history)
                        .stroke(coin.change >= 0 ? .green : .red, style: StrokeStyle(lineWidth: 1.5, lineJoin: .round))
                        .frame(width: 60, height: 26)
                    VStack(alignment: .trailing, spacing: 2) {
                        Text(coin.value, format: .currency(code: "USD").precision(.fractionLength(0)))
                            .font(.headline)
                        Text(coin.change, format: .percent.precision(.fractionLength(1)).sign(strategy: .always()))
                            .font(.caption)
                            .foregroundStyle(coin.change >= 0 ? .green : .red)
                    }
                    .frame(width: 84, alignment: .trailing)
                }
            }
        }
    }
}

struct Sparkline: Shape {
    var values: [Double]

    func path(in rect: CGRect) -> Path {
        guard let low = values.min(), let high = values.max(), high > low else { return Path() }
        return Path { path in
            for (index, value) in values.enumerated() {
                let point = CGPoint(
                    x: rect.minX + rect.width * CGFloat(index) / CGFloat(values.count - 1),
                    y: rect.maxY - rect.height * CGFloat((value - low) / (high - low))
                )
                index == 0 ? path.move(to: point) : path.addLine(to: point)
            }
        }
    }
}

#Preview {
    CryptoPortfolioView()
}
