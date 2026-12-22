import SwiftUI

// MARK: - Model

struct TransitStop: Identifiable, Hashable {
    let id: String
    let name: String
    let transfers: [String]
    let accessible: Bool
    let minutesFromStart: Int
}

struct TransitLine: Identifiable, Hashable {
    let id: String
    let name: String
    let color: Color
    let headwayMinutes: Int
    let stops: [TransitStop]
    var alert: String?

    static let network: [TransitLine] = [
        TransitLine(id: "R", name: "Harbor Line", color: .red, headwayMinutes: 6, stops: [
            TransitStop(id: "R1", name: "Pier 9", transfers: [], accessible: true, minutesFromStart: 0),
            TransitStop(id: "R2", name: "Customs House", transfers: ["B"], accessible: true, minutesFromStart: 3),
            TransitStop(id: "R3", name: "Market Square", transfers: ["G", "B"], accessible: true, minutesFromStart: 5),
            TransitStop(id: "R4", name: "Foundry Row", transfers: [], accessible: false, minutesFromStart: 8),
            TransitStop(id: "R5", name: "University", transfers: ["G"], accessible: true, minutesFromStart: 11),
            TransitStop(id: "R6", name: "Elm Park", transfers: [], accessible: true, minutesFromStart: 14),
            TransitStop(id: "R7", name: "Northgate", transfers: [], accessible: true, minutesFromStart: 18)
        ], alert: nil),
        TransitLine(id: "G", name: "Garden Line", color: .green, headwayMinutes: 8, stops: [
            TransitStop(id: "G1", name: "Botanic Gardens", transfers: [], accessible: true, minutesFromStart: 0),
            TransitStop(id: "G2", name: "Market Square", transfers: ["R", "B"], accessible: true, minutesFromStart: 4),
            TransitStop(id: "G3", name: "Civic Center", transfers: [], accessible: false, minutesFromStart: 6),
            TransitStop(id: "G4", name: "University", transfers: ["R"], accessible: true, minutesFromStart: 9),
            TransitStop(id: "G5", name: "Lakeside", transfers: [], accessible: true, minutesFromStart: 13)
        ], alert: "Civic Center elevator out of service until Friday."),
        TransitLine(id: "B", name: "Bay Line", color: .blue, headwayMinutes: 10, stops: [
            TransitStop(id: "B1", name: "Airport", transfers: [], accessible: true, minutesFromStart: 0),
            TransitStop(id: "B2", name: "Cargo Depot", transfers: [], accessible: true, minutesFromStart: 6),
            TransitStop(id: "B3", name: "Customs House", transfers: ["R"], accessible: true, minutesFromStart: 12),
            TransitStop(id: "B4", name: "Market Square", transfers: ["R", "G"], accessible: true, minutesFromStart: 14),
            TransitStop(id: "B5", name: "Stadium", transfers: [], accessible: true, minutesFromStart: 19),
            TransitStop(id: "B6", name: "Westfield", transfers: [], accessible: false, minutesFromStart: 23)
        ], alert: nil)
    ]

    static func color(for id: String) -> Color {
        network.first { $0.id == id }?.color ?? .gray
    }

    /// Minutes until the next train reaches `stop`, derived from a fixed schedule anchored to midnight.
    func nextArrivals(at stop: TransitStop, now: Date, reversed: Bool) -> [Int] {
        let total = stops.last?.minutesFromStart ?? 0
        let offset = reversed ? total - stop.minutesFromStart : stop.minutesFromStart
        let minuteOfDay = Calendar.current.component(.hour, from: now) * 60 + Calendar.current.component(.minute, from: now)
        let first = (headwayMinutes - ((minuteOfDay - offset) % headwayMinutes + headwayMinutes) % headwayMinutes) % headwayMinutes
        return [first, first + headwayMinutes, first + headwayMinutes * 2]
    }
}

// MARK: - Screen

struct MetroLineGuide: View {
    @State private var lineID = TransitLine.network[0].id
    @State private var reversed = false
    @State private var selectedStop: TransitStop?
    @State private var favorites: Set<String> = ["R3"]

    private var line: TransitLine { TransitLine.network.first { $0.id == lineID } ?? TransitLine.network[0] }
    private var orderedStops: [TransitStop] { reversed ? line.stops.reversed() : line.stops }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    linePicker
                    directionHeader
                    if let alert = line.alert {
                        Label(alert, systemImage: "exclamationmark.triangle.fill")
                            .font(.subheadline)
                            .padding(12)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(.yellow.opacity(0.2), in: RoundedRectangle(cornerRadius: 12))
                    }
                    TimelineView(.everyMinute) { context in
                        VStack(spacing: 0) {
                            ForEach(Array(orderedStops.enumerated()), id: \.element.id) { index, stop in
                                StopRow(
                                    stop: stop,
                                    lineColor: line.color,
                                    isFirst: index == 0,
                                    isLast: index == orderedStops.count - 1,
                                    isFavorite: favorites.contains(stop.id),
                                    nextArrival: line.nextArrivals(at: stop, now: context.date, reversed: reversed).first ?? 0
                                )
                                .contentShape(Rectangle())
                                .onTapGesture { selectedStop = stop }
                                .accessibilityAddTraits(.isButton)
                            }
                        }
                    }
                }
                .padding()
            }
            .navigationTitle("Lines")
            .sheet(item: $selectedStop) { stop in
                StopDetailSheet(line: line, stop: stop, reversed: reversed, isFavorite: Binding(
                    get: { favorites.contains(stop.id) },
                    set: { if $0 { favorites.insert(stop.id) } else { favorites.remove(stop.id) } }
                ))
                .presentationDetents([.medium])
            }
            .sensoryFeedback(.selection, trigger: lineID)
        }
    }

    private var linePicker: some View {
        HStack(spacing: 10) {
            ForEach(TransitLine.network) { item in
                Button {
                    withAnimation(.snappy) { lineID = item.id }
                } label: {
                    HStack(spacing: 6) {
                        LineBadge(id: item.id, color: item.color)
                        Text(item.name).font(.subheadline.weight(.semibold)).lineLimit(1)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 8)
                    .background(item.id == lineID ? item.color.opacity(0.18) : Color(.secondarySystemBackground), in: Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(item.id == lineID ? .isSelected : [])
            }
        }
    }

    private var directionHeader: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text("Towards").font(.caption).foregroundStyle(.secondary)
                Text(orderedStops.last?.name ?? "").font(.title2.bold())
                Text("Every \(line.headwayMinutes) min").font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            Button {
                withAnimation(.spring) { reversed.toggle() }
            } label: {
                Image(systemName: "arrow.up.arrow.down")
                    .font(.headline)
                    .padding(12)
                    .background(Color(.secondarySystemBackground), in: Circle())
            }
            .accessibilityLabel("Reverse direction")
        }
    }
}

// MARK: - Subviews

struct LineBadge: View {
    let id: String
    let color: Color
    var size: CGFloat = 24

    var body: some View {
        Text(id)
            .font(.system(size: size * 0.55, weight: .heavy, design: .rounded))
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(color, in: Circle())
            .accessibilityLabel("\(id) line")
    }
}

struct StopRow: View {
    let stop: TransitStop
    let lineColor: Color
    let isFirst: Bool
    let isLast: Bool
    let isFavorite: Bool
    let nextArrival: Int

    var body: some View {
        HStack(alignment: .center, spacing: 14) {
            ZStack {
                VStack(spacing: 0) {
                    Rectangle().fill(isFirst ? .clear : lineColor)
                    Rectangle().fill(isLast ? .clear : lineColor)
                }
                .frame(width: 6)
                Circle()
                    .fill(Color(.systemBackground))
                    .stroke(lineColor, lineWidth: stop.transfers.isEmpty ? 3 : 5)
                    .frame(width: stop.transfers.isEmpty ? 16 : 22, height: stop.transfers.isEmpty ? 16 : 22)
            }
            .frame(width: 24)

            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(stop.name).font(.body.weight(stop.transfers.isEmpty ? .regular : .semibold))
                    if isFavorite {
                        Image(systemName: "star.fill").font(.caption).foregroundStyle(.yellow)
                            .accessibilityLabel("Favorite")
                    }
                    if !stop.accessible {
                        Image(systemName: "figure.roll").font(.caption).foregroundStyle(.secondary)
                            .overlay(Rectangle().frame(height: 1.5).rotationEffect(.degrees(-45)).foregroundStyle(.secondary))
                            .accessibilityLabel("Not step-free")
                    }
                }
                if !stop.transfers.isEmpty {
                    HStack(spacing: 4) {
                        ForEach(stop.transfers, id: \.self) { id in
                            LineBadge(id: id, color: TransitLine.color(for: id), size: 18)
                        }
                    }
                }
            }
            Spacer()
            Text(nextArrival == 0 ? "Now" : "\(nextArrival) min")
                .font(.subheadline.monospacedDigit().weight(.medium))
                .foregroundStyle(nextArrival <= 2 ? lineColor : .secondary)
        }
        .frame(minHeight: 60)
        .accessibilityElement(children: .combine)
    }
}

struct StopDetailSheet: View {
    let line: TransitLine
    let stop: TransitStop
    let reversed: Bool
    @Binding var isFavorite: Bool

    var body: some View {
        NavigationStack {
            TimelineView(.everyMinute) { context in
                List {
                    Section("Next trains towards \((reversed ? line.stops.first : line.stops.last)?.name ?? "")") {
                        ForEach(line.nextArrivals(at: stop, now: context.date, reversed: reversed), id: \.self) { minutes in
                            LabeledContent {
                                Text(context.date.addingTimeInterval(Double(minutes) * 60), format: .dateTime.hour().minute())
                            } label: {
                                Label(minutes == 0 ? "Arriving" : "In \(minutes) min", systemImage: "tram.fill")
                            }
                        }
                    }
                    Section("Station") {
                        LabeledContent("Step-free access", value: stop.accessible ? "Yes" : "No")
                        LabeledContent("Transfers", value: stop.transfers.isEmpty ? "None" : stop.transfers.joined(separator: ", "))
                        Toggle("Favorite station", isOn: $isFavorite)
                    }
                }
            }
            .navigationTitle(stop.name)
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}

#Preview {
    MetroLineGuide()
}
