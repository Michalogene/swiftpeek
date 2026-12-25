import Charts
import SwiftUI

struct RingProgress: Identifiable {
    let id: String
    let value: Double
    let goal: Double
    let unit: String
    let colors: [Color]

    var fraction: Double { value / goal }
}

struct ActivityRing: View {
    var progress: Double
    var colors: [Color]
    var lineWidth: CGFloat = 22

    var body: some View {
        ZStack {
            Circle()
                .stroke(colors[0].opacity(0.2), lineWidth: lineWidth)
            Circle()
                .trim(from: 0, to: min(progress, 1))
                .stroke(
                    AngularGradient(
                        gradient: Gradient(colors: colors),
                        center: .center,
                        startAngle: .degrees(0),
                        endAngle: .degrees(360 * min(progress, 1))
                    ),
                    style: StrokeStyle(lineWidth: lineWidth, lineCap: .round)
                )
                .rotationEffect(.degrees(-90))
                .shadow(color: .black.opacity(0.25), radius: 3)
        }
        .padding(lineWidth / 2)
    }
}

struct StepEntry: Identifiable {
    var id: Int { hour }
    let hour: Int
    let steps: Int
}

struct Workout: Identifiable {
    let id = UUID()
    let name: String
    let symbol: String
    let duration: Duration
    let calories: Int
    let color: Color
}

struct FitnessSummaryView: View {
    @Environment(\.colorScheme) private var colorScheme
    @State private var ringProgress = 1.0

    private let rings = [
        RingProgress(id: "Move", value: 486, goal: 600, unit: "KCAL", colors: [.red, .pink]),
        RingProgress(id: "Exercise", value: 34, goal: 30, unit: "MIN", colors: [.green, .mint]),
        RingProgress(id: "Stand", value: 8, goal: 12, unit: "HRS", colors: [.cyan, .blue]),
    ]

    private let steps: [StepEntry] = zip(6...21, [120, 840, 1530, 400, 260, 310, 980, 1240, 350, 280, 190, 620, 1810, 940, 300, 90])
        .map { StepEntry(hour: $0, steps: $1) }

    private let workouts = [
        Workout(name: "Outdoor Run", symbol: "figure.run", duration: .seconds(1930), calories: 312, color: .green),
        Workout(name: "Strength", symbol: "figure.strengthtraining.traditional", duration: .seconds(2705), calories: 198, color: .orange),
        Workout(name: "Yoga", symbol: "figure.yoga", duration: .seconds(1200), calories: 64, color: .purple),
    ]

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 20) {
                    ringsCard
                    stepsCard
                    workoutsCard
                }
                .padding()
            }
            .background(Color(.systemGroupedBackground))
            .navigationTitle("Summary")
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Image(systemName: "person.crop.circle.fill")
                        .font(.title2)
                        .foregroundStyle(.tint)
                }
            }
        }
        .tint(.green)
    }

    private var ringsCard: some View {
        HStack(spacing: 24) {
            ZStack {
                ForEach(Array(rings.enumerated()), id: \.element.id) { index, ring in
                    ActivityRing(progress: ring.fraction * ringProgress, colors: ring.colors, lineWidth: 16)
                        .padding(CGFloat(index) * 19)
                }
            }
            .frame(width: 150, height: 150)

            VStack(alignment: .leading, spacing: 10) {
                ForEach(rings) { ring in
                    VStack(alignment: .leading, spacing: 0) {
                        Text(ring.id)
                            .font(.subheadline)
                        (Text(ring.value, format: .number) + Text("/\(ring.goal, specifier: "%.0f")") + Text(ring.unit).font(.caption))
                            .font(.system(.title3, design: .rounded, weight: .semibold))
                            .foregroundStyle(ring.colors[0])
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .cardStyle()
    }

    private var stepsCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Label("Steps", systemImage: "shoeprints.fill")
                    .font(.headline)
                    .foregroundStyle(.orange)
                Spacer()
                Text(steps.reduce(0) { $0 + $1.steps }, format: .number)
                    .font(.title2.bold().monospacedDigit())
            }
            Chart(steps) { entry in
                BarMark(
                    x: .value("Hour", entry.hour),
                    y: .value("Steps", entry.steps),
                    width: .fixed(10)
                )
                .foregroundStyle(.orange.gradient)
                .cornerRadius(4)

                RuleMark(y: .value("Average", 640))
                    .lineStyle(StrokeStyle(lineWidth: 1, dash: [4, 4]))
                    .foregroundStyle(.secondary)
            }
            .chartXScale(domain: 5...22)
            .chartXAxis {
                AxisMarks(values: [6, 12, 18]) { value in
                    AxisGridLine()
                    AxisValueLabel {
                        if let hour = value.as(Int.self) {
                            Text("\(hour):00")
                        }
                    }
                }
            }
            .frame(height: 140)
        }
        .cardStyle()
    }

    private var workoutsCard: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Workouts").font(.headline)
            ForEach(workouts) { workout in
                HStack(spacing: 14) {
                    Image(systemName: workout.symbol)
                        .font(.title3)
                        .foregroundStyle(workout.color)
                        .frame(width: 44, height: 44)
                        .background(workout.color.opacity(0.15), in: Circle())
                    VStack(alignment: .leading) {
                        Text(workout.name)
                        Text(workout.duration, format: .time(pattern: .minuteSecond))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Text("\(workout.calories) kcal")
                        .font(.callout.monospacedDigit())
                        .foregroundStyle(workout.color)
                }
                if workout.id != workouts.last?.id {
                    Divider().padding(.leading, 58)
                }
            }
        }
        .cardStyle()
    }
}

private struct CardStyle: ViewModifier {
    func body(content: Content) -> some View {
        content
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color(.secondarySystemGroupedBackground))
            .clipShape(.rect(cornerRadius: 20, style: .continuous))
    }
}

private extension View {
    func cardStyle() -> some View { modifier(CardStyle()) }
}

#Preview("Summary") {
    FitnessSummaryView()
}
