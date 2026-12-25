import Charts
import SwiftUI

enum SleepStage: String, CaseIterable, Plottable {
    case awake = "Awake"
    case rem = "REM"
    case core = "Core"
    case deep = "Deep"

    var color: Color {
        switch self {
        case .awake: .orange
        case .rem: .cyan
        case .core: .blue
        case .deep: .indigo
        }
    }
}

struct SleepSegment: Identifiable {
    let id = UUID()
    let stage: SleepStage
    let start: Date
    let end: Date

    var minutes: Double { end.timeIntervalSince(start) / 60 }
}

struct SleepReportView: View {
    private static let bedtime = Calendar.current.date(bySettingHour: 23, minute: 10, second: 0, of: .now)!

    private let segments: [SleepSegment] = {
        var cursor = bedtime
        let plan: [(SleepStage, Int)] = [(.awake, 8), (.core, 42), (.deep, 48), (.core, 35), (.rem, 22), (.core, 50), (.deep, 31), (.awake, 5), (.core, 62), (.rem, 38), (.core, 44), (.rem, 41), (.awake, 6)]
        return plan.map { stage, minutes in
            defer { cursor = cursor.addingTimeInterval(TimeInterval(minutes * 60)) }
            return SleepSegment(stage: stage, start: cursor, end: cursor.addingTimeInterval(TimeInterval(minutes * 60)))
        }
    }()

    private func total(_ stage: SleepStage) -> Double {
        segments.lazy.filter { $0.stage == stage }.map(\.minutes).reduce(0, +)
    }

    private var asleep: Double { SleepStage.allCases.filter { $0 != .awake }.map(total).reduce(0, +) }

    private func format(_ minutes: Double) -> String {
        Duration.seconds(minutes * 60).formatted(.units(allowed: [.hours, .minutes], width: .narrow))
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    scoreCard
                    stagesCard
                    Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 12) {
                        GridRow {
                            metric("Heart rate", value: "54", unit: "BPM", symbol: "heart.fill", color: .red)
                            metric("Breathing", value: "14.5", unit: "br/min", symbol: "lungs.fill", color: .teal)
                        }
                        GridRow {
                            metric("Wrist temp.", value: "+0.2", unit: "°C", symbol: "thermometer.medium", color: .orange)
                            metric("Blood oxygen", value: "97", unit: "%", symbol: "drop.fill", color: .blue)
                        }
                    }
                    tip
                }
                .padding()
            }
            .background(Color(uiColor: .systemGroupedBackground))
            .navigationTitle("Last Night")
        }
    }

    private var scoreCard: some View {
        HStack(spacing: 20) {
            ZStack {
                Circle().stroke(.quaternary, lineWidth: 12)
                Circle()
                    .trim(from: 0, to: 0.86)
                    .stroke(.indigo.gradient, style: .init(lineWidth: 12, lineCap: .round))
                    .rotationEffect(.degrees(-90))
                VStack(spacing: -2) {
                    Text("86").font(.system(size: 34, weight: .bold, design: .rounded))
                    Text("Score").font(.caption2).foregroundStyle(.secondary)
                }
            }
            .frame(width: 104, height: 104)
            VStack(alignment: .leading, spacing: 4) {
                Text("Good night!").font(.title3.bold())
                Text("You slept **\(format(asleep))**, that's _38 minutes more_ than your average.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding()
        .background(.background.secondary, in: .rect(cornerRadius: 20))
    }

    private var stagesCard: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Stages").font(.headline)
            Chart(segments) { segment in
                RectangleMark(
                    xStart: .value("Start", segment.start),
                    xEnd: .value("End", segment.end),
                    y: .value("Stage", segment.stage.rawValue)
                )
                .foregroundStyle(by: .value("Stage", segment.stage.rawValue))
                .clipShape(RoundedRectangle(cornerRadius: 4))
            }
            .chartForegroundStyleScale(domain: SleepStage.allCases.map(\.rawValue), range: SleepStage.allCases.map(\.color))
            .chartYScale(domain: SleepStage.allCases.map(\.rawValue))
            .chartXAxis {
                AxisMarks(values: .stride(by: .hour, count: 2)) { _ in
                    AxisGridLine()
                    AxisValueLabel(format: .dateTime.hour())
                }
            }
            .chartLegend(.hidden)
            .frame(height: 170)

            ForEach(SleepStage.allCases, id: \.self) { stage in
                HStack {
                    Circle().fill(stage.color).frame(width: 9)
                    Text(stage.rawValue)
                    Spacer()
                    Text(format(total(stage))).monospacedDigit().foregroundStyle(.secondary)
                    Text(total(stage) / segments.map(\.minutes).reduce(0, +), format: .percent.rounded(increment: 1))
                        .fontWeight(.medium)
                        .frame(width: 48, alignment: .trailing)
                }
                .font(.subheadline)
            }
        }
        .padding()
        .background(.background.secondary, in: .rect(cornerRadius: 20))
    }

    private func metric(_ title: String, value: String, unit: String, symbol: String, color: Color) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Label {
                Text(title).foregroundStyle(.secondary)
            } icon: {
                Image(systemName: symbol).foregroundStyle(color)
            }
            .font(.caption.weight(.semibold))
            Text("\(Text(value).font(.title2.bold())) \(Text(unit).font(.caption).foregroundStyle(.secondary))")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding()
        .background(.background.secondary, in: .rect(cornerRadius: 16))
    }

    private var tip: some View {
        GroupBox {
            Text("Going to bed before **23:00** gives you, on average, 24 more minutes of deep sleep.")
                .font(.subheadline)
                .frame(maxWidth: .infinity, alignment: .leading)
        } label: {
            Label("Tip", systemImage: "lightbulb.max")
        }
        .backgroundStyle(.indigo.opacity(0.12))
    }
}

#Preview {
    SleepReportView()
}
