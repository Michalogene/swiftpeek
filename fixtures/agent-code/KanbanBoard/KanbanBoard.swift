import SwiftUI
import UniformTypeIdentifiers

enum Priority: String, Codable, CaseIterable {
    case low
    case medium
    case high

    var title: String {
        switch self {
        case .low: "Low"
        case .medium: "Medium"
        case .high: "High"
        }
    }

    var tint: Color {
        switch self {
        case .low: .green
        case .medium: .orange
        case .high: .red
        }
    }
}

enum KanbanStatus: String, Codable, CaseIterable, Identifiable {
    case backlog
    case inProgress
    case review
    case done

    var id: String { rawValue }

    var title: String {
        switch self {
        case .backlog: "Backlog"
        case .inProgress: "In progress"
        case .review: "Review"
        case .done: "Done"
        }
    }

    var tint: Color {
        switch self {
        case .backlog: .gray
        case .inProgress: .blue
        case .review: .purple
        case .done: .green
        }
    }
}

struct KanbanCard: Identifiable, Codable, Hashable, Transferable {
    var id: UUID
    var title: String
    var detail: String
    var priority: Priority
    var status: KanbanStatus

    static var transferRepresentation: some TransferRepresentation {
        CodableRepresentation(contentType: .json)
    }

    static let samples: [KanbanCard] = [
        KanbanCard(id: UUID(), title: "Audit onboarding copy", detail: "Check tone and legal lines with Priya", priority: .medium, status: .backlog),
        KanbanCard(id: UUID(), title: "Draft pricing page", detail: "Three tiers with an annual toggle", priority: .high, status: .backlog),
        KanbanCard(id: UUID(), title: "Sync offline queue", detail: "Retry with exponential backoff", priority: .high, status: .inProgress),
        KanbanCard(id: UUID(), title: "Empty state illustrations", detail: "Start with SF Symbols placeholders", priority: .low, status: .inProgress),
        KanbanCard(id: UUID(), title: "Fix date picker crash on iPad", detail: "Reproduced on iPadOS 18.2", priority: .high, status: .review),
        KanbanCard(id: UUID(), title: "Accessibility audit", detail: "VoiceOver pass on checkout", priority: .medium, status: .review),
        KanbanCard(id: UUID(), title: "Release notes 4.2", detail: "Draft is in the shared doc", priority: .low, status: .done),
        KanbanCard(id: UUID(), title: "Dark mode contrast pass", detail: "Shipped in 4.1", priority: .medium, status: .done)
    ]
}

@Observable
final class KanbanBoardModel {
    var cards: [KanbanCard] = KanbanCard.samples

    func cards(in status: KanbanStatus) -> [KanbanCard] {
        cards.filter { $0.status == status }
    }

    func move(_ incoming: [KanbanCard], to status: KanbanStatus, before target: KanbanCard? = nil) {
        for card in incoming {
            if let target, target.id == card.id {
                continue
            }
            cards.removeAll { $0.id == card.id }
            var moved = card
            moved.status = status
            if let target, let index = cards.firstIndex(where: { $0.id == target.id }) {
                cards.insert(moved, at: index)
            } else {
                cards.append(moved)
            }
        }
    }
}

struct KanbanBoard: View {
    @State private var model = KanbanBoardModel()
    @State private var targetedStatus: KanbanStatus?

    var body: some View {
        NavigationStack {
            ScrollView(.horizontal) {
                HStack(alignment: .top, spacing: 16) {
                    ForEach(KanbanStatus.allCases) { status in
                        column(status)
                    }
                }
                .padding()
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.viewAligned)
            .background(Color(uiColor: .systemGroupedBackground))
            .navigationTitle("Sprint 14")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("New card", systemImage: "plus") {
                        addCard()
                    }
                }
            }
        }
    }

    private func column(_ status: KanbanStatus) -> some View {
        let cards = model.cards(in: status)
        return VStack(alignment: .leading, spacing: 12) {
            HStack {
                Circle()
                    .fill(status.tint)
                    .frame(width: 10, height: 10)
                Text(status.title)
                    .font(.headline)
                Text("\(cards.count)")
                    .font(.caption.bold())
                    .padding(.horizontal, 8)
                    .padding(.vertical, 2)
                    .background(.quaternary, in: Capsule())
                Spacer()
            }
            .padding(.horizontal, 4)
            ForEach(cards) { card in
                cardView(card)
            }
            if cards.isEmpty {
                Text("Drop cards here")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, minHeight: 80)
                    .overlay {
                        RoundedRectangle(cornerRadius: 14)
                            .strokeBorder(style: StrokeStyle(lineWidth: 1, dash: [6]))
                            .foregroundStyle(.secondary)
                    }
            }
        }
        .padding(12)
        .frame(width: 280, alignment: .top)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(
            targetedStatus == status ? status.tint.opacity(0.15) : Color(uiColor: .secondarySystemGroupedBackground),
            in: RoundedRectangle(cornerRadius: 20)
        )
        .overlay {
            RoundedRectangle(cornerRadius: 20)
                .stroke(status.tint, lineWidth: targetedStatus == status ? 2 : 0)
        }
        .dropDestination(for: KanbanCard.self) { items, _ in
            model.move(items, to: status)
            return true
        } isTargeted: { isTargeted in
            if isTargeted {
                targetedStatus = status
            } else if targetedStatus == status {
                targetedStatus = nil
            }
        }
        .animation(.snappy, value: targetedStatus)
    }

    private func cardView(_ card: KanbanCard) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(card.priority.title)
                    .font(.caption2.bold())
                    .foregroundStyle(card.priority.tint)
                Spacer()
                Image(systemName: "line.3.horizontal")
                    .foregroundStyle(.tertiary)
            }
            Text(card.title)
                .font(.subheadline.weight(.semibold))
                .multilineTextAlignment(.leading)
            Text(card.detail)
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(2)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(uiColor: .systemBackground), in: RoundedRectangle(cornerRadius: 14))
        .shadow(color: .black.opacity(0.06), radius: 6, y: 3)
        .contentShape(.rect)
        .draggable(card) {
            Text(card.title)
                .font(.subheadline.bold())
                .padding(12)
                .background(Color(uiColor: .systemBackground), in: RoundedRectangle(cornerRadius: 12))
        }
        .dropDestination(for: KanbanCard.self) { items, _ in
            model.move(items, to: card.status, before: card)
            return true
        }
    }

    private func addCard() {
        let card = KanbanCard(
            id: UUID(),
            title: "Untitled task",
            detail: "Add a description",
            priority: .low,
            status: .backlog
        )
        withAnimation(.snappy) {
            model.cards.append(card)
        }
    }
}

#Preview {
    KanbanBoard()
}

#Preview("Dark") {
    KanbanBoard()
        .preferredColorScheme(.dark)
}
