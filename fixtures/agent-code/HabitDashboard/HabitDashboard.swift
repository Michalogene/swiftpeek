import SwiftUI
import Charts

enum ChartRange: String, CaseIterable, Identifiable {
    case week = "7 Days"
    case month = "30 Days"

    var id: String { rawValue }

    var dayCount: Int {
        switch self {
        case .week: 7
        case .month: 30
        }
    }
}

struct Habit: Identifiable, Hashable {
    let id = UUID()
    let name: String
    let symbol: String
    let tint: Color
    let target: Int
    var todayDone: Int
    var streak: Int
    var weekCompleted: Int

    var isDoneToday: Bool { todayDone >= target }
    var weeklyProgress: Double { min(Double(weekCompleted) / 7.0, 1.0) }

    static let sample: [Habit] = [
        Habit(name: "Meditate", symbol: "brain.head.profile", tint: .indigo, target: 1, todayDone: 1, streak: 12, weekCompleted: 6),
        Habit(name: "Read 20 pages", symbol: "book.fill", tint: .teal, target: 1, todayDone: 0, streak: 4, weekCompleted: 5),
        Habit(name: "Run 5 km", symbol: "figure.run", tint: .orange, target: 1, todayDone: 0, streak: 2, weekCompleted: 3),
        Habit(name: "Drink water", symbol: "drop.fill", tint: .blue, target: 8, todayDone: 5, streak: 21, weekCompleted: 7)
    ]
}

struct DayProgress: Identifiable {
    let id = UUID()
    let date: Date
    let completed: Int
    let goal: Int

    static func series(count: Int) -> [DayProgress] {
        let calendar = Calendar.current
        let pattern = [3, 4, 2, 5, 4, 6, 3, 5, 4, 2, 6, 4, 3, 5]
        return (0..<count).map { offset in
            let date = calendar.date(byAdding: .day, value: offset - count + 1, to: .now) ?? .now
            return DayProgress(date: date, completed: pattern[offset % pattern.count], goal: 4)
        }
    }
}

struct HabitDashboard: View {
    @State private var habits: [Habit] = Habit.sample
    @State private var range: ChartRange = .week
    @State private var selectedDate: Date?

    private var days: [DayProgress] {
        DayProgress.series(count: range.dayCount)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    ringsSection
                    streakSection
                    chartSection
                    checklistSection
                }
                .padding()
            }
            .background(Color(uiColor: .systemGroupedBackground))
            .navigationTitle("Habits")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Picker("Range", selection: $range) {
                        ForEach(ChartRange.allCases) { option in
                            Text(option.rawValue).tag(option)
                        }
                    }
                    .pickerStyle(.menu)
                }
            }
        }
    }

    private var ringsSection: some View {
        HStack(spacing: 20) {
            ForEach(habits.prefix(3)) { habit in
                VStack(spacing: 8) {
                    ZStack {
                        Circle()
                            .stroke(habit.tint.opacity(0.2), lineWidth: 10)
                        Circle()
                            .trim(from: 0, to: habit.weeklyProgress)
                            .stroke(habit.tint.gradient, style: StrokeStyle(lineWidth: 10, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                        Text(habit.weeklyProgress, format: .percent.precision(.fractionLength(0)))
                            .font(.headline.monospacedDigit())
                            .contentTransition(.numericText(value: habit.weeklyProgress))
                    }
                    .frame(width: 88, height: 88)
                    .animation(.spring(duration: 0.8), value: habit.weeklyProgress)
                    Text(habit.name)
                        .font(.caption)
                        .lineLimit(1)
                }
                .frame(maxWidth: .infinity)
            }
        }
    }

    private var streakSection: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 12) {
                ForEach(habits) { habit in
                    VStack(alignment: .leading, spacing: 6) {
                        Label("\(habit.streak) day streak", systemImage: "flame.fill")
                            .font(.subheadline.bold())
                            .foregroundStyle(.orange)
                            .symbolEffect(.bounce, value: habit.streak)
                        Text(habit.name)
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                    .padding()
                    .frame(width: 170, alignment: .leading)
                    .background(Color(uiColor: .secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16))
                }
            }
            .padding(.horizontal, 2)
        }
        .scrollIndicators(.hidden)
    }

    private var chartSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Completions")
                .font(.headline)
            Chart {
                ForEach(days) { day in
                    BarMark(
                        x: .value("Day", day.date, unit: .day),
                        y: .value("Completed", day.completed)
                    )
                    .foregroundStyle(day.completed >= day.goal ? Color.green.gradient : Color.blue.gradient)
                    .cornerRadius(6)
                }
                RuleMark(y: .value("Goal", 4))
                    .foregroundStyle(.secondary)
                    .lineStyle(StrokeStyle(lineWidth: 1, dash: [4]))
            }
            .chartYScale(domain: 0...7)
            .chartXAxis {
                AxisMarks(values: .stride(by: .day, count: range == .week ? 1 : 7)) { _ in
                    AxisValueLabel(format: .dateTime.weekday(.abbreviated))
                }
            }
            .chartXSelection(value: $selectedDate)
            .frame(height: 200)
            Text(selectionSummary)
                .font(.caption)
                .foregroundStyle(.secondary)
                .contentTransition(.numericText())
        }
        .padding()
        .background(Color(uiColor: .secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16))
    }

    private var selectionSummary: String {
        guard let selectedDate,
              let day = days.min(by: { abs($0.date.timeIntervalSince(selectedDate)) < abs($1.date.timeIntervalSince(selectedDate)) }) else {
            return "Select a bar to inspect a day"
        }
        return "\(day.completed) of \(day.goal) habits completed"
    }

    private var checklistSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Today")
                .font(.headline)
            ForEach(habits) { habit in
                HStack(spacing: 14) {
                    Image(systemName: habit.symbol)
                        .font(.title3)
                        .foregroundStyle(habit.tint)
                        .frame(width: 32)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(habit.name)
                            .font(.body.weight(.medium))
                        Text("\(habit.todayDone) of \(habit.target) today")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button {
                        advance(habit)
                    } label: {
                        Image(systemName: habit.isDoneToday ? "checkmark.circle.fill" : "circle")
                            .font(.title2)
                            .foregroundStyle(habit.isDoneToday ? .green : .secondary)
                            .contentTransition(.symbolEffect(.replace))
                    }
                    .buttonStyle(.plain)
                    .sensoryFeedback(.success, trigger: habit.isDoneToday)
                }
                .padding()
                .background(Color(uiColor: .secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16))
            }
        }
    }

    private func advance(_ habit: Habit) {
        guard let index = habits.firstIndex(of: habit) else { return }
        withAnimation(.snappy) {
            if habits[index].isDoneToday {
                habits[index].todayDone = 0
            } else {
                habits[index].todayDone += 1
            }
        }
    }
}

#Preview {
    HabitDashboard()
}

#Preview("Dark") {
    HabitDashboard()
        .preferredColorScheme(.dark)
}
