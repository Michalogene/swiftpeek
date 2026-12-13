import SwiftUI

struct Habit: Identifiable {
    let id: Int
    let name: String
    let symbol: String
    var done: [Bool]
}

struct ProgressRing: View {
    var progress: Double
    var color: Color

    var body: some View {
        ZStack {
            Circle()
                .stroke(color.opacity(0.2), lineWidth: 10)
            Circle()
                .trim(from: 0, to: progress)
                .stroke(color, style: StrokeStyle(lineWidth: 10, lineCap: .round))
                .rotationEffect(.degrees(-90))
            Text(progress, format: .percent.precision(.fractionLength(0)))
                .font(.title3.bold())
        }
    }
}

struct HabitTrackerView: View {
    private let days = ["M", "T", "W", "T", "F", "S", "S"]
    @State private var habits = [
        Habit(id: 1, name: "Read 20 pages", symbol: "book.fill", done: [true, true, false, true, true, false, false]),
        Habit(id: 2, name: "Walk 8k steps", symbol: "figure.walk", done: [true, false, true, true, false, true, false]),
        Habit(id: 3, name: "No sugar", symbol: "leaf.fill", done: [false, false, true, true, true, true, false]),
    ]

    private var completion: Double {
        let all = habits.flatMap(\.done)
        guard !all.isEmpty else { return 0 }
        return Double(all.filter { $0 }.count) / Double(all.count)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 24) {
                    ProgressRing(progress: completion, color: .mint)
                        .frame(width: 120, height: 120)
                        .padding(.top)

                    ForEach($habits) { $habit in
                        VStack(alignment: .leading, spacing: 10) {
                            Label(habit.name, systemImage: habit.symbol)
                                .font(.headline)
                            HStack(spacing: 8) {
                                ForEach(days.indices, id: \.self) { day in
                                    Button {
                                        habit.done[day].toggle()
                                    } label: {
                                        Text(days[day])
                                            .font(.caption.bold())
                                            .frame(width: 34, height: 34)
                                            .background(
                                                Circle().fill(habit.done[day] ? Color.mint : Color.gray.opacity(0.15))
                                            )
                                            .foregroundStyle(habit.done[day] ? .white : .primary)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }
                        .padding()
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(.background, in: RoundedRectangle(cornerRadius: 14))
                        .shadow(color: .black.opacity(0.06), radius: 6, y: 2)
                    }
                }
                .padding(.horizontal)
            }
            .background(Color(.systemGroupedBackground))
            .navigationTitle("This Week")
        }
    }
}

#Preview {
    HabitTrackerView()
}
