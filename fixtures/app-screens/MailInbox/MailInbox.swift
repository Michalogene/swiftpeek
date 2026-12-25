import SwiftUI

struct Mail: Identifiable, Hashable {
    let id = UUID()
    var sender: String
    var subject: String
    var preview: String
    var received: Date
    var isUnread = false
    var isFlagged = false
    var attachments = 0
    var labels: Set<MailLabel> = []
}

enum MailLabel: String, CaseIterable, Codable {
    case work, travel, finance

    var color: Color {
        switch self {
        case .work: .blue
        case .travel: .teal
        case .finance: .green
        }
    }
}

enum MailFilter: String, CaseIterable, Identifiable {
    case all = "All"
    case unread = "Unread"
    case flagged = "Flagged"
    var id: String { rawValue }
}

struct MailInboxView: View {
    @State private var mails: [Mail] = .samples
    @State private var filter: MailFilter = .all
    @State private var searchText = ""
    @State private var selection = Set<Mail.ID>()

    private var filtered: [Mail] {
        mails
            .filter { mail in
                switch filter {
                case .all: true
                case .unread: mail.isUnread
                case .flagged: mail.isFlagged
                }
            }
            .filter { searchText.isEmpty || $0.subject.localizedCaseInsensitiveContains(searchText) }
            .sorted(using: KeyPathComparator(\.received, order: .reverse))
    }

    var body: some View {
        NavigationStack {
            List(selection: $selection) {
                Picker("Filter", selection: $filter) {
                    ForEach(MailFilter.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .listRowSeparator(.hidden)

                ForEach(filtered) { mail in
                    NavigationLink(value: mail) {
                        MailRow(mail: mail)
                    }
                    .swipeActions(edge: .leading, allowsFullSwipe: true) {
                        Button { toggle(\.isUnread, of: mail) } label: {
                            Label(mail.isUnread ? "Read" : "Unread", systemImage: "envelope.badge")
                        }
                        .tint(.blue)
                    }
                    .swipeActions {
                        Button("Delete", systemImage: "trash", role: .destructive) {
                            mails.removeAll { $0.id == mail.id }
                        }
                        Button("Flag", systemImage: "flag") { toggle(\.isFlagged, of: mail) }
                            .tint(.orange)
                    }
                }
            }
            .listStyle(.plain)
            .animation(.default, value: filter)
            .navigationTitle("Inbox")
            .navigationSubtitle("\(mails.filter(\.isUnread).count) unread")
            .navigationDestination(for: Mail.self) { mail in
                ScrollView { Text(mail.preview).padding() }
                    .navigationTitle(mail.subject)
            }
            .searchable(text: $searchText, prompt: "Search mail")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) { EditButton() }
                ToolbarItemGroup(placement: .bottomBar) {
                    Button("Filter", systemImage: "line.3.horizontal.decrease.circle") {}
                    Spacer()
                    VStack(spacing: 0) {
                        Text("Updated just now").font(.caption)
                        Text("^[\(mails.filter(\.isUnread).count) unread message](inflect: true)")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Compose", systemImage: "square.and.pencil") {}
                }
            }
        }
    }

    private func toggle(_ keyPath: WritableKeyPath<Mail, Bool>, of mail: Mail) {
        guard let index = mails.firstIndex(where: { $0.id == mail.id }) else { return }
        mails[index][keyPath: keyPath].toggle()
    }
}

struct MailRow: View {
    let mail: Mail

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Circle()
                .fill(mail.isUnread ? Color.accentColor : .clear)
                .frame(width: 10, height: 10)
                .padding(.top, 6)
            VStack(alignment: .leading, spacing: 3) {
                HStack {
                    Text(mail.sender).font(.headline).lineLimit(1)
                    Spacer()
                    if mail.isFlagged {
                        Image(systemName: "flag.fill").foregroundStyle(.orange).font(.caption)
                    }
                    Text(mail.received, format: .relative(presentation: .named, unitsStyle: .abbreviated))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                HStack(spacing: 4) {
                    Text(mail.subject).font(.subheadline)
                    if mail.attachments > 0 {
                        Image(systemName: "paperclip").font(.caption).foregroundStyle(.secondary)
                    }
                }
                Text(mail.preview)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                if !mail.labels.isEmpty {
                    HStack {
                        ForEach(mail.labels.sorted { $0.rawValue < $1.rawValue }, id: \.self) { label in
                            Text(label.rawValue.capitalized)
                                .font(.caption2.weight(.semibold))
                                .padding(.horizontal, 8)
                                .padding(.vertical, 3)
                                .foregroundStyle(label.color)
                                .background(label.color.opacity(0.14), in: .capsule)
                        }
                    }
                    .padding(.top, 2)
                }
            }
        }
        .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] + 20 }
    }
}

extension [Mail] {
    static var samples: [Mail] {
        [
            Mail(sender: "Priya Raman", subject: "Q3 roadmap review", preview: "Hi team, I've attached the latest version of the roadmap. Please leave comments before Thursday so that we can lock the scope.", received: .now.addingTimeInterval(-900), isUnread: true, attachments: 2, labels: [.work]),
            Mail(sender: "Airline Alerts", subject: "Your gate has changed", preview: "Flight AF 1234 to Lisbon now departs from gate K42. Boarding starts at 17:20.", received: .now.addingTimeInterval(-7_200), isUnread: true, isFlagged: true, labels: [.travel]),
            Mail(sender: "Jonas", subject: "Dinner on Saturday?", preview: "We found a new place by the river, are you two free?", received: .now.addingTimeInterval(-86_400)),
            Mail(sender: "City Bank", subject: "Your statement is ready", preview: "Your monthly statement for May is now available in the app.", received: .now.addingTimeInterval(-3 * 86_400), attachments: 1, labels: [.finance, .work]),
        ]
    }
}

#Preview {
    MailInboxView()
}
