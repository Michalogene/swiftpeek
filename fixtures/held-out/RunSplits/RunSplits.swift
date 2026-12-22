import SwiftUI
import Charts

// MARK: - Model

struct Split: Identifiable {
    let id: Int          // kilometre number, 1-based
    let paceSeconds: Int // seconds per km
    let heartRate: Int
    let elevationGain: Int

    var paceText: String { String(format: "%d:%02d", paceSeconds / 60, paceSeconds % 60) }
}

struct HeartZone: Identifiable {
    var id: Int { number }
    let number: Int
    let name: String
    let minutes: Double
    let color: Color
}

struct RunWorkout {
    let title: String
    let date: Date
    let distanceKm: Double
    let duration: Duration
    let calories: Int
    let cadence: Int
    let splits: [Split]
    let zones: [HeartZone]

    var averagePace: Int { splits.isEmpty ? 0 : splits.map(\.paceSeconds).reduce(0, +) / splits.count }
    var fastest: Split? { splits.min { $0.paceSeconds < $1.paceSeconds } }
    var averageHeartRate: Int { splits.isEmpty ? 0 : splits.map(\.heartRate).reduce(0, +) / splits.count }

    static let sample: RunWorkout = {
        let paces = [338, 331, 327, 335, 342, 329, 324, 333, 340, 318]
        let hr = [142, 151, 156, 158, 160, 161, 163, 164, 166, 172]
        let gain = [4, 12, 2, 18, 22, 3, 1, 9, 14, 0]
        let splits = paces.indices.map { Split(id: $0 + 1, paceSeconds: paces[$0], heartRate: hr[$0], elevationGain: gain[$0]) }
        return RunWorkout(
            title: "Sunday Long Run",
            date: Calendar.current.date(byAdding: .day, value: -1, to: .now) ?? .now,
            distanceKm: 10.02,
            duration: .seconds(paces.reduce(0, +)),
            calories: 712,
            cadence: 172,
            splits: splits,
            zones: [
                HeartZone(number: 1, name: "Recovery", minutes: 3.5, color: .gray),
                HeartZone(number: 2, name: "Endurance", minutes: 11.2, color: .blue),
                HeartZone(number: 3, name: "Tempo", minutes: 25.8, color: .green),
                HeartZone(number: 4, name: "Threshold", minutes: 13.4, color: .orange),
                HeartZone(number: 5, name: "Max", minutes: 2.0, color: .red)
            ]
        )
    }()
}

enum SplitMetric: String, CaseIterable, Identifiable {
    case pace = "Pace", heartRate = "Heart Rate"
    var id: Self { self }
}

// MARK: - Screen

struct RunSplits: View {
    private let run = RunWorkout.sample
    @State private var metric: SplitMetric = .pace
    @State private var selectedKm: Int?

    private var selectedSplit: Split? { selectedKm.flatMap { km in run.splits.first { $0.id == km } } }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    header
                    statsGrid
                    splitsChart
                    zonesCard
                    splitsTable
                }
                .padding()
            }
            .navigationTitle(run.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ShareLink(item: "\(run.title): \(run.distanceKm.formatted(.number.precision(.fractionLength(2)))) km at \(format(pace: run.averagePace))/km")
            }
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(run.date, format: .dateTime.weekday(.wide).month().day().hour().minute())
                .font(.subheadline)
                .foregroundStyle(.secondary)
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Text(run.distanceKm, format: .number.precision(.fractionLength(2)))
                    .font(.system(size: 64, weight: .heavy, design: .rounded).italic())
                Text("KM").font(.title2.bold()).foregroundStyle(.secondary)
            }
            .foregroundStyle(LinearGradient(colors: [.yellow, .orange], startPoint: .leading, endPoint: .trailing))
            .accessibilityElement(children: .combine)
        }
    }

    private var statsGrid: some View {
        Grid(alignment: .leading, horizontalSpacing: 20, verticalSpacing: 16) {
            GridRow {
                stat("Time", run.duration.formatted(.time(pattern: .hourMinuteSecond)))
                stat("Avg Pace", format(pace: run.averagePace) + " /km")
                stat("Avg HR", "\(run.averageHeartRate) bpm")
            }
            GridRow {
                stat("Calories", "\(run.calories)")
                stat("Cadence", "\(run.cadence) spm")
                stat("Elevation", "\(run.splits.map(\.elevationGain).reduce(0, +)) m")
            }
        }
    }

    private var splitsChart: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("Metric", selection: $metric) {
                ForEach(SplitMetric.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)

            Text(selectedSplit.map { "KM \($0.id): \(format(pace: $0.paceSeconds)) /km · \($0.heartRate) bpm" } ?? "Tap or drag to inspect a split")
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)

            Chart {
                ForEach(run.splits) { split in
                    switch metric {
                    case .pace:
                        BarMark(x: .value("KM", split.id), yStart: .value("Base", 300), yEnd: .value("Pace", split.paceSeconds), width: .ratio(0.7))
                            .foregroundStyle(split.id == run.fastest?.id ? Color.orange : Color.yellow.opacity(selectedKm == nil || selectedKm == split.id ? 0.9 : 0.4))
                            .cornerRadius(4)
                    case .heartRate:
                        LineMark(x: .value("KM", split.id), y: .value("BPM", split.heartRate))
                            .foregroundStyle(.red)
                            .interpolationMethod(.monotone)
                            .symbol(.circle)
                    }
                }
                if metric == .pace {
                    RuleMark(y: .value("Average", run.averagePace))
                        .foregroundStyle(Color.secondary)
                        .lineStyle(StrokeStyle(lineWidth: 1, dash: [4, 4]))
                        .annotation(position: .top, alignment: .trailing) {
                            Text("avg \(format(pace: run.averagePace))").font(.caption2).foregroundStyle(.secondary)
                        }
                }
            }
            .chartYScale(domain: metric == .pace ? 300...350 : 130...180)
            .chartYAxis {
                AxisMarks(position: .leading) { value in
                    AxisGridLine()
                    AxisValueLabel {
                        if let v = value.as(Int.self) {
                            Text(metric == .pace ? format(pace: v) : "\(v)")
                        }
                    }
                }
            }
            .chartXAxis { AxisMarks(values: Array(1...run.splits.count)) }
            .chartXSelection(value: $selectedKm)
            .frame(height: 220)
            .animation(.easeInOut, value: metric)
            .accessibilityLabel("\(metric.rawValue) per kilometre chart")
        }
        .padding()
        .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 20))
    }

    private var zonesCard: some View {
        let total = run.zones.reduce(0) { $0 + $1.minutes }
        return VStack(alignment: .leading, spacing: 10) {
            Text("Heart rate zones").font(.headline)
            GeometryReader { proxy in
                HStack(spacing: 2) {
                    ForEach(run.zones) { zone in
                        zone.color.frame(width: max(0, proxy.size.width * zone.minutes / total - 2))
                    }
                }
            }
            .frame(height: 14)
            .clipShape(Capsule())
            .accessibilityHidden(true)
            ForEach(run.zones) { zone in
                HStack {
                    Circle().fill(zone.color).frame(width: 10, height: 10)
                    Text("Zone \(zone.number) · \(zone.name)")
                    Spacer()
                    Text("\(Int(zone.minutes.rounded())) min").monospacedDigit().foregroundStyle(.secondary)
                }
                .font(.subheadline)
                .accessibilityElement(children: .combine)
            }
        }
        .padding()
        .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 20))
    }

    private var splitsTable: some View {
        VStack(spacing: 0) {
            HStack {
                Text("KM").frame(width: 36, alignment: .leading)
                Text("Pace").frame(maxWidth: .infinity, alignment: .leading)
                Text("HR").frame(width: 50, alignment: .trailing)
                Text("Elev").frame(width: 50, alignment: .trailing)
            }
            .font(.caption.bold())
            .foregroundStyle(.secondary)
            .padding(.bottom, 8)
            ForEach(run.splits) { split in
                HStack {
                    Text("\(split.id)").frame(width: 36, alignment: .leading)
                    HStack(spacing: 6) {
                        Text(split.paceText)
                        if split.id == run.fastest?.id {
                            Image(systemName: "bolt.fill").foregroundStyle(.orange).accessibilityLabel("Fastest")
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    Text("\(split.heartRate)").frame(width: 50, alignment: .trailing)
                    Text("+\(split.elevationGain)").frame(width: 50, alignment: .trailing)
                }
                .font(.subheadline.monospacedDigit())
                .padding(.vertical, 8)
                .background(selectedKm == split.id ? Color.yellow.opacity(0.15) : .clear)
                .accessibilityElement(children: .combine)
                Divider()
            }
        }
    }

    private func stat(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(value).font(.title3.bold().monospacedDigit())
            Text(title).font(.caption).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }

    private func format(pace: Int) -> String {
        String(format: "%d:%02d", pace / 60, pace % 60)
    }
}

#Preview {
    RunSplits()
        .preferredColorScheme(.dark)
}
