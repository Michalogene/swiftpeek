import SwiftUI

struct TripStop: Identifiable {
    enum Kind { case flight, hotel, food, sight }

    let id = UUID()
    let time: DateComponents
    let title: String
    let detail: String
    let kind: Kind
    var isDone = false
}

struct TripDay: Identifiable {
    let id: Int
    let title: String
    let stops: [TripStop]
}

extension TripStop.Kind {
    var style: (symbol: String, color: Color) {
        switch self {
        case .flight: ("airplane", .blue)
        case .hotel: ("bed.double.fill", .indigo)
        case .food: ("cup.and.saucer.fill", .brown)
        case .sight: ("camera.fill", .pink)
        }
    }
}

extension TripDay {
    static let kyoto: [TripDay] = [
        TripDay(id: 1, title: "Arrival", stops: [
            TripStop(time: .init(hour: 9, minute: 35), title: "Land at Kansai", detail: "JL 408 · Terminal 1", kind: .flight, isDone: true),
            TripStop(time: .init(hour: 12, minute: 0), title: "Check in", detail: "Hotel Kanra, Shimogyo", kind: .hotel, isDone: true),
            TripStop(time: .init(hour: 15, minute: 30), title: "Matcha at Nakamura", detail: "Uji · 25 min by train", kind: .food),
            TripStop(time: .init(hour: 18, minute: 15), title: "Fushimi Inari at dusk", detail: "Wear good shoes: 10,000 gates and 233 m to climb", kind: .sight),
        ]),
        TripDay(id: 2, title: "Temples", stops: []),
        TripDay(id: 3, title: "Arashiyama", stops: []),
        TripDay(id: 4, title: "Nara", stops: []),
    ]
}

struct TripItineraryView: View {
    let days = TripDay.kyoto
    @State private var selectedDay = 1
    @Namespace private var dayNamespace
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 0, pinnedViews: [.sectionHeaders]) {
                header
                Section {
                    timeline
                        .padding()
                } header: {
                    daySelector
                }
            }
        }
        .ignoresSafeArea(edges: .top)
        .overlay(alignment: .topLeading) {
            Button { dismiss() } label: {
                Image(systemName: "chevron.left")
                    .font(.headline)
                    .padding(12)
                    .background(.ultraThinMaterial, in: Circle())
            }
            .tint(.white)
            .padding(.leading)
        }
    }

    private var header: some View {
        ZStack(alignment: .bottomLeading) {
            Rectangle()
                .fill(
                    MeshGradient(width: 3, height: 2, points: [
                        [0, 0], [0.5, 0], [1, 0],
                        [0, 1], [0.6, 1], [1, 1],
                    ], colors: [.orange, .pink, .purple, .red, .orange, .indigo])
                )
            Image(systemName: "mountain.2.fill")
                .resizable()
                .scaledToFit()
                .foregroundStyle(.black.opacity(0.2))
                .frame(maxWidth: .infinity)
                .offset(y: 30)
            LinearGradient(colors: [.clear, .black.opacity(0.6)], startPoint: .center, endPoint: .bottom)
            VStack(alignment: .leading, spacing: 4) {
                Text("Japan 🇯🇵")
                    .font(.subheadline.smallCaps())
                    .kerning(1.2)
                Text("Four days in Kyoto")
                    .font(.system(.largeTitle, design: .serif, weight: .bold))
                HStack(spacing: 12) {
                    Label("Apr 3 – 6", systemImage: "calendar")
                    Label("2 travelers", systemImage: "person.2")
                }
                .font(.footnote)
                .labelStyle(.titleAndIcon)
            }
            .foregroundStyle(.white)
            .padding()
        }
        .frame(height: 320)
        .clipped()
    }

    private var daySelector: some View {
        HStack(spacing: 4) {
            ForEach(days) { day in
                Button {
                    withAnimation(.bouncy) { selectedDay = day.id }
                } label: {
                    VStack(spacing: 2) {
                        Text("Day \(day.id)").font(.subheadline.bold())
                        Text(day.title).font(.caption2).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 10)
                    .background {
                        if selectedDay == day.id {
                            RoundedRectangle(cornerRadius: 12)
                                .fill(.tint.opacity(0.15))
                                .matchedGeometryEffect(id: "day", in: dayNamespace)
                        }
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(8)
        .background(.bar)
        .overlay(alignment: .bottom) { Divider() }
    }

    @ViewBuilder
    private var timeline: some View {
        if let day = days.first(where: { $0.id == selectedDay }), !day.stops.isEmpty {
            VStack(spacing: 0) {
                ForEach(day.stops) { stop in
                    StopRow(stop: stop, isLast: stop.id == day.stops.last?.id)
                }
            }
        } else {
            ContentUnavailableView("Nothing planned", systemImage: "map", description: Text("Add a stop to this day."))
                .frame(minHeight: 300)
        }
    }
}

struct StopRow: View {
    let stop: TripStop
    let isLast: Bool

    private var time: Date { Calendar.current.date(from: stop.time) ?? .now }

    var body: some View {
        HStack(alignment: .top, spacing: 14) {
            VStack(spacing: 0) {
                ZStack {
                    Circle().fill(stop.kind.style.color.opacity(stop.isDone ? 1 : 0.15))
                    Image(systemName: stop.isDone ? "checkmark" : stop.kind.style.symbol)
                        .font(.footnote.bold())
                        .foregroundStyle(stop.isDone ? .white : stop.kind.style.color)
                }
                .frame(width: 34, height: 34)
                if !isLast {
                    Rectangle()
                        .fill(.quaternary)
                        .frame(width: 2)
                        .frame(maxHeight: .infinity)
                }
            }
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline) {
                    Text(stop.title).font(.headline).strikethrough(stop.isDone, color: .secondary)
                    Spacer()
                    Text(time, format: .dateTime.hour().minute())
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                Text(stop.detail)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.bottom, 28)
        }
    }
}

#Preview {
    TripItineraryView()
}
