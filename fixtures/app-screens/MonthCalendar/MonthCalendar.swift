import SwiftUI

struct CalendarEvent: Identifiable {
    let id = UUID()
    let title: String
    let day: Int
    let interval: DateInterval
    let color: Color
    let location: String?
}

struct MonthCalendarView: View {
    @State private var month: Date = Calendar.current.date(from: DateComponents(year: 2025, month: 6, day: 1))!
    @State private var selected: Date = Calendar.current.date(from: DateComponents(year: 2025, month: 6, day: 12))!

    private let calendar = Calendar.current
    private let columns = Array(repeating: GridItem(.flexible(), spacing: 0), count: 7)

    private var weekdaySymbols: [String] {
        let symbols = calendar.veryShortStandaloneWeekdaySymbols
        let shift = calendar.firstWeekday - 1
        return Array(symbols[shift...] + symbols[..<shift])
    }

    private var days: [Date?] {
        guard let range = calendar.range(of: .day, in: .month, for: month),
              let interval = calendar.dateInterval(of: .month, for: month) else { return [] }
        let offset = (calendar.component(.weekday, from: interval.start) - calendar.firstWeekday + 7) % 7
        return Array(repeating: nil, count: offset) + range.compactMap { day in
            calendar.date(byAdding: .day, value: day - 1, to: interval.start)
        }
    }

    private var events: [CalendarEvent] {
        func event(_ title: String, _ day: Int, _ hour: Int, _ minutes: Int, _ color: Color, _ location: String? = nil) -> CalendarEvent {
            let start = calendar.date(from: DateComponents(year: 2025, month: 6, day: day, hour: hour))!
            return CalendarEvent(title: title, day: day, interval: DateInterval(start: start, duration: Double(minutes) * 60), color: color, location: location)
        }
        return [
            event("Design critique", 12, 10, 45, .purple, "Room 4B"),
            event("Lunch with Sara", 12, 12, 60, .orange, "Café Lumière"),
            event("Dentist", 12, 16, 30, .red),
            event("Flight to Oslo", 17, 7, 130, .blue),
            event("Conference", 18, 9, 480, .green),
            event("Conference", 19, 9, 480, .green),
            event("Rent", 1, 8, 10, .gray),
        ]
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                monthHeader
                grid
                Divider()
                agenda
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Today") { selected = .now }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("New Event", systemImage: "plus") {}
                }
            }
            .navigationBarTitleDisplayMode(.inline)
        }
        .tint(.red)
    }

    private var monthHeader: some View {
        HStack {
            Text(month, format: .dateTime.month(.wide)).font(.title.bold())
                + Text(" ") + Text(month, format: .dateTime.year()).font(.title).foregroundStyle(.secondary)
            Spacer()
            Group {
                Button("Previous", systemImage: "chevron.left") { move(by: -1) }
                Button("Next", systemImage: "chevron.right") { move(by: 1) }
            }
            .labelStyle(.iconOnly)
            .fontWeight(.semibold)
            .padding(.leading, 12)
        }
        .padding(.horizontal)
        .padding(.bottom, 12)
    }

    private var grid: some View {
        LazyVGrid(columns: columns, spacing: 6) {
            ForEach(Array(weekdaySymbols.enumerated()), id: \.offset) { _, symbol in
                Text(symbol)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
            }
            ForEach(days.indices, id: \.self) { index in
                if let day = days[index] {
                    dayCell(day)
                } else {
                    Color.clear.frame(height: 48)
                }
            }
        }
        .padding(.horizontal, 8)
        .padding(.bottom, 10)
        .gesture(
            DragGesture(minimumDistance: 30)
                .onEnded { value in move(by: value.translation.width < 0 ? 1 : -1) }
        )
    }

    private func dayCell(_ day: Date) -> some View {
        let isSelected = calendar.isDate(day, inSameDayAs: selected)
        let isToday = calendar.isDateInToday(day)
        let number = calendar.component(.day, from: day)
        let dayEvents = events.filter { $0.day == number }
        return Button {
            selected = day
        } label: {
            VStack(spacing: 4) {
                Text(number, format: .number)
                    .font(.system(.body, design: .rounded).weight(isSelected || isToday ? .bold : .regular))
                    .foregroundStyle(isSelected ? .white : isToday ? .red : calendar.isDateInWeekend(day) ? .secondary : .primary)
                    .frame(width: 34, height: 34)
                    .background {
                        if isSelected { Circle().fill(.red) }
                    }
                HStack(spacing: 3) {
                    ForEach(dayEvents.prefix(3)) { event in
                        Circle().fill(event.color).frame(width: 5, height: 5)
                    }
                }
                .frame(height: 5)
            }
            .frame(maxWidth: .infinity)
            .frame(height: 48)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(day.formatted(date: .complete, time: .omitted))
    }

    private var agenda: some View {
        let number = calendar.component(.day, from: selected)
        return List {
            Section(selected.formatted(.dateTime.weekday(.wide).month().day())) {
                ForEach(events.filter { $0.day == number }.sorted { $0.interval.start < $1.interval.start }) { event in
                    HStack(spacing: 12) {
                        RoundedRectangle(cornerRadius: 2)
                            .fill(event.color)
                            .frame(width: 4)
                        VStack(alignment: .leading) {
                            Text(event.title).fontWeight(.medium)
                            if let location = event.location {
                                Label(location, systemImage: "mappin.and.ellipse")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        Spacer()
                        VStack(alignment: .trailing) {
                            Text(event.interval.start, format: .dateTime.hour().minute())
                            Text(event.interval.end, format: .dateTime.hour().minute()).foregroundStyle(.secondary)
                        }
                        .font(.caption)
                    }
                }
            }
        }
        .listStyle(.plain)
    }

    private func move(by value: Int) {
        guard let next = calendar.date(byAdding: .month, value: value, to: month) else { return }
        withAnimation { month = next }
    }
}

#Preview {
    MonthCalendarView()
}
