import SwiftUI
import Charts

// MARK: - Model

struct EnergySample: Identifiable {
    let id: Int
    let label: String
    let produced: Double
    let consumed: Double
}

struct UsageSlice: Identifiable {
    var id: String { name }
    let name: String
    let kwh: Double
    let color: Color
    let symbol: String
}

enum EnergyPeriod: String, CaseIterable, Identifiable {
    case day = "Today"
    case week = "This Week"
    var id: Self { self }
}

enum EnergyData {
    static func samples(for period: EnergyPeriod) -> [EnergySample] {
        switch period {
        case .day:
            return (0..<24).map { hour in
                let x = Double(hour)
                let sun = max(0, sin((x - 6) / 13 * .pi)) * 4.3
                let morning = (7...9).contains(hour) ? 1.3 : 0
                let evening = (17...21).contains(hour) ? 2.0 : 0
                let base = 0.55 + 0.12 * Double(hour % 3)
                return EnergySample(id: hour, label: String(format: "%02d:00", hour), produced: sun, consumed: base + morning + evening)
            }
        case .week:
            let days = Calendar.current.shortWeekdaySymbols
            let produced = [26.4, 31.2, 18.9, 29.7, 33.5, 35.1, 30.2]
            let consumed = [24.1, 22.8, 25.6, 23.0, 27.4, 31.9, 29.3]
            return days.indices.map { i in
                EnergySample(id: i, label: days[i], produced: produced[i], consumed: consumed[i])
            }
        }
    }

    static let breakdown: [UsageSlice] = [
        UsageSlice(name: "Heat pump", kwh: 9.4, color: .orange, symbol: "heat.waves"),
        UsageSlice(name: "EV charging", kwh: 7.1, color: .green, symbol: "bolt.car"),
        UsageSlice(name: "Kitchen", kwh: 3.2, color: .pink, symbol: "refrigerator"),
        UsageSlice(name: "Laundry", kwh: 2.4, color: .purple, symbol: "washer"),
        UsageSlice(name: "Other", kwh: 2.0, color: .gray, symbol: "ellipsis.circle")
    ]
}

// MARK: - Screen

struct SolarDashboard: View {
    @State private var period: EnergyPeriod = .day
    @State private var selectedIndex: Int?
    @State private var exportToGrid = true
    private let batteryLevel = 0.72

    private var samples: [EnergySample] { EnergyData.samples(for: period) }
    private var totalProduced: Double { samples.reduce(0) { $0 + $1.produced } }
    private var totalConsumed: Double { samples.reduce(0) { $0 + $1.consumed } }
    private var selfSufficiency: Double {
        let covered = samples.reduce(0) { $0 + min($1.produced, $1.consumed) }
        return totalConsumed > 0 ? covered / totalConsumed : 0
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    Picker("Period", selection: $period) {
                        ForEach(EnergyPeriod.allCases) { Text($0.rawValue).tag($0) }
                    }
                    .pickerStyle(.segmented)

                    HStack(spacing: 12) {
                        MetricTile(title: "Produced", value: totalProduced, symbol: "sun.max.fill", tint: .orange)
                        MetricTile(title: "Used", value: totalConsumed, symbol: "house.fill", tint: .blue)
                    }

                    productionCard
                    HStack(spacing: 12) {
                        batteryCard
                        sufficiencyCard
                    }
                    breakdownCard
                }
                .padding()
            }
            .background(Color(.systemGroupedBackground))
            .navigationTitle("Energy")
            .toolbar {
                Menu {
                    Toggle("Export surplus to grid", isOn: $exportToGrid)
                } label: {
                    Image(systemName: "slider.horizontal.3")
                        .accessibilityLabel("Energy settings")
                }
            }
            .onChange(of: period) { selectedIndex = nil }
        }
    }

    private var productionCard: some View {
        Card(title: "Production vs. usage", symbol: "chart.xyaxis.line") {
            let selected = selectedIndex.flatMap { i in samples.first { $0.id == i } }
            Group {
                if let selected {
                    Text("\(selected.label): \(selected.produced, format: .number.precision(.fractionLength(1))) kWh produced, \(selected.consumed, format: .number.precision(.fractionLength(1))) kWh used")
                } else {
                    Text("Drag across the chart to inspect")
                }
            }
            .font(.caption)
            .foregroundStyle(.secondary)

            Chart {
                ForEach(samples) { s in
                    AreaMark(x: .value("Time", s.id), y: .value("Produced", s.produced))
                        .interpolationMethod(.catmullRom)
                        .foregroundStyle(LinearGradient(colors: [.orange.opacity(0.6), .orange.opacity(0.05)], startPoint: .top, endPoint: .bottom))
                    LineMark(x: .value("Time", s.id), y: .value("Used", s.consumed))
                        .interpolationMethod(.catmullRom)
                        .foregroundStyle(.blue)
                        .lineStyle(StrokeStyle(lineWidth: 2))
                }
                if let selected {
                    RuleMark(x: .value("Selected", selected.id))
                        .foregroundStyle(Color.secondary.opacity(0.5))
                }
            }
            .chartXSelection(value: $selectedIndex)
            .chartXAxis {
                AxisMarks(values: .automatic(desiredCount: period == .day ? 5 : 7)) { value in
                    AxisGridLine()
                    AxisValueLabel {
                        if let i = value.as(Int.self), samples.indices.contains(i) {
                            Text(period == .day ? String(samples[i].label.prefix(2)) : samples[i].label)
                        }
                    }
                }
            }
            .chartYAxisLabel("kWh")
            .frame(height: 200)
            .accessibilityLabel("Production versus usage chart")

            HStack(spacing: 16) {
                Label("Solar", systemImage: "circle.fill").foregroundStyle(.orange)
                Label("Home", systemImage: "circle.fill").foregroundStyle(.blue)
            }
            .font(.caption)
            .labelStyle(LegendLabelStyle())
        }
    }

    private var batteryCard: some View {
        Card(title: "Battery", symbol: "battery.75percent") {
            Gauge(value: batteryLevel) {
                Image(systemName: "bolt.fill")
            } currentValueLabel: {
                Text(batteryLevel, format: .percent.precision(.fractionLength(0)))
            }
            .gaugeStyle(.accessoryCircularCapacity)
            .tint(.green)
            .scaleEffect(1.3)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 10)
            Text("≈ 9 h backup")
                .font(.caption)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity)
        }
    }

    private var sufficiencyCard: some View {
        Card(title: "Self-powered", symbol: "leaf.fill") {
            Text(selfSufficiency, format: .percent.precision(.fractionLength(0)))
                .font(.system(size: 40, weight: .bold, design: .rounded))
                .contentTransition(.numericText())
                .frame(maxWidth: .infinity)
            ProgressView(value: selfSufficiency)
                .tint(.mint)
            Text(exportToGrid ? "Surplus sent to grid" : "Surplus kept in battery")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private var breakdownCard: some View {
        Card(title: "Where it went today", symbol: "chart.pie.fill") {
            HStack(alignment: .center, spacing: 16) {
                Chart(EnergyData.breakdown) { slice in
                    SectorMark(angle: .value("kWh", slice.kwh), innerRadius: .ratio(0.6), angularInset: 2)
                        .foregroundStyle(slice.color)
                        .cornerRadius(4)
                }
                .frame(width: 130, height: 130)
                .accessibilityHidden(true)

                VStack(alignment: .leading, spacing: 8) {
                    ForEach(EnergyData.breakdown) { slice in
                        HStack {
                            Image(systemName: slice.symbol)
                                .foregroundStyle(slice.color)
                                .frame(width: 22)
                            Text(slice.name)
                            Spacer()
                            Text("\(slice.kwh, format: .number.precision(.fractionLength(1))) kWh")
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        }
                        .font(.footnote)
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
    }
}

// MARK: - Components

struct Card<Content: View>: View {
    let title: String
    let symbol: String
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label(title, systemImage: symbol)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(.secondary)
            content
        }
        .padding()
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 18))
    }
}

struct MetricTile: View {
    let title: String
    let value: Double
    let symbol: String
    let tint: Color

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Image(systemName: symbol)
                .font(.title3)
                .foregroundStyle(tint)
            Text("\(value, format: .number.precision(.fractionLength(1))) kWh")
                .font(.title2.bold())
                .contentTransition(.numericText())
            Text(title)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .padding()
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 18))
        .accessibilityElement(children: .combine)
    }
}

struct LegendLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 4) {
            configuration.icon.font(.system(size: 8))
            configuration.title.foregroundStyle(.primary)
        }
    }
}

#Preview {
    SolarDashboard()
}
