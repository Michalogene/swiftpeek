import SwiftUI

struct Event: Identifiable {
    let id: Int
    let title: String
    let start: Date
    let durationMinutes: Int
    let location: String?
    let category: Category

    enum Category {
        case work, personal, health

        var color: Color {
            switch self {
            case .work: .blue
            case .personal: .purple
            case .health: .green
            }
        }
    }
}

struct AgendaView: View {
    private static let base = Date(timeIntervalSince1970: 1_767_225_600)

    private let events: [Event] = [
        Event(id: 1, title: "Standup", start: base.addingTimeInterval(9 * 3600), durationMinutes: 15, location: "Zoom", category: .work),
        Event(id: 2, title: "Design review", start: base.addingTimeInterval(11 * 3600), durationMinutes: 60, location: "Room 4B", category: .work),
        Event(id: 3, title: "Lunch with Priya", start: base.addingTimeInterval(12.5 * 3600), durationMinutes: 45, location: nil, category: .personal),
        Event(id: 4, title: "Yoga", start: base.addingTimeInterval(18 * 3600), durationMinutes: 60, location: "Studio 2", category: .health),
        Event(id: 5, title: "Dentist", start: base.addingTimeInterval(33 * 3600), durationMinutes: 30, location: "Main St Clinic", category: .health),
    ]

    private var grouped: [(day: Date, events: [Event])] {
        let calendar = Calendar.current
        let days = Dictionary(grouping: events) { calendar.startOfDay(for: $0.start) }
        return days.keys.sorted().map { ($0, days[$0] ?? []) }
    }

    var body: some View {
        NavigationStack {
            List {
                ForEach(grouped, id: \.day) { group in
                    Section(group.day.formatted(.dateTime.weekday(.wide).month().day())) {
                        ForEach(group.events) { event in
                            EventRow(event: event)
                        }
                    }
                }
            }
            .navigationTitle("Agenda")
        }
    }
}

struct EventRow: View {
    let event: Event

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            RoundedRectangle(cornerRadius: 2)
                .fill(event.category.color)
                .frame(width: 4)
            VStack(alignment: .leading, spacing: 4) {
                Text(event.title)
                    .font(.headline)
                Text(event.start, style: .time)
                    + Text(" · \(event.durationMinutes) min")
                if let location = event.location {
                    Label(location, systemImage: "mappin.and.ellipse")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .font(.subheadline)
        }
        .padding(.vertical, 2)
    }
}

#Preview {
    AgendaView()
}
