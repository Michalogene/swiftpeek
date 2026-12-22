import SwiftUI

// MARK: - Model

enum BookFormat: String, CaseIterable, Identifiable {
    case all = "All", print = "Print", ebook = "eBook", audio = "Audiobook"
    var id: Self { self }

    var symbol: String {
        switch self {
        case .all: "books.vertical"
        case .print: "book.closed"
        case .ebook: "ipad"
        case .audio: "headphones"
        }
    }
}

struct CatalogItem: Identifiable, Hashable {
    let id: String
    let title: String
    let author: String
    let year: Int
    let format: BookFormat
    let branch: String
    let copies: Int
    var available: Int
    var holdQueue: Int
    let hue: Double
    let summary: String

    var isAvailable: Bool { available > 0 }
    var initials: String {
        title.split(separator: " ").prefix(2).compactMap { $0.first.map(String.init) }.joined()
    }
}

@MainActor
@Observable
final class CatalogStore {
    var items: [CatalogItem] = [
        CatalogItem(id: "b1", title: "The Glass Orchard", author: "Mirela Voss", year: 2023, format: .print, branch: "Central", copies: 4, available: 1, holdQueue: 0, hue: 0.33, summary: "A family of fruit growers confronts a drought that exposes decades of secrets."),
        CatalogItem(id: "b2", title: "Low Tide Atlas", author: "Kenji Arata", year: 2021, format: .ebook, branch: "Digital", copies: 10, available: 0, holdQueue: 7, hue: 0.55, summary: "Essays mapping the vanishing coastlines of the Pacific."),
        CatalogItem(id: "b3", title: "Quiet Engines", author: "Dana Whitlow", year: 2019, format: .audio, branch: "Digital", copies: 6, available: 2, holdQueue: 0, hue: 0.08, summary: "The untold history of the women who built early computers."),
        CatalogItem(id: "b4", title: "A Field Guide to Fog", author: "Ines Carrow", year: 2024, format: .print, branch: "Northside", copies: 2, available: 0, holdQueue: 3, hue: 0.62, summary: "Poems written over a single winter in a lighthouse keeper's cottage."),
        CatalogItem(id: "b5", title: "Saltwater Ledger", author: "Tomas Reyes", year: 2022, format: .print, branch: "Central", copies: 3, available: 3, holdQueue: 0, hue: 0.12, summary: "A merchant's account books unlock a mystery in 1840s Valparaíso."),
        CatalogItem(id: "b6", title: "Making Small Things", author: "Priya Nandakumar", year: 2020, format: .ebook, branch: "Digital", copies: 8, available: 5, holdQueue: 0, hue: 0.9, summary: "A practical guide to woodworking in apartments and tiny spaces."),
        CatalogItem(id: "b7", title: "Northern Static", author: "Ola Brekke", year: 2018, format: .audio, branch: "Digital", copies: 3, available: 0, holdQueue: 12, hue: 0.72, summary: "A radio operator in the Arctic picks up a signal that shouldn't exist."),
        CatalogItem(id: "b8", title: "Bread for Strangers", author: "Lucía Ferrante", year: 2024, format: .print, branch: "Eastgate", copies: 5, available: 2, holdQueue: 0, hue: 0.03, summary: "Short stories set in a neighborhood bakery that never closes.")
    ]
    var holds: Set<String> = []
    var lastMessage: String?

    func toggleHold(for item: CatalogItem) {
        guard let index = items.firstIndex(where: { $0.id == item.id }) else { return }
        if holds.contains(item.id) {
            holds.remove(item.id)
            items[index].holdQueue = max(0, items[index].holdQueue - 1)
            lastMessage = "Hold cancelled for \(item.title)"
        } else {
            holds.insert(item.id)
            items[index].holdQueue += 1
            lastMessage = item.isAvailable
                ? "\(item.title) is ready for pickup at \(item.branch)"
                : "You're #\(items[index].holdQueue) in line for \(item.title)"
        }
    }

    func results(query: String, format: BookFormat, availableOnly: Bool) -> [CatalogItem] {
        items.filter { item in
            (format == .all || item.format == format)
            && (!availableOnly || item.isAvailable)
            && (query.isEmpty || item.title.localizedStandardContains(query) || item.author.localizedStandardContains(query))
        }
    }
}

// MARK: - Screen

struct LibraryCatalog: View {
    @State private var store = CatalogStore()
    @State private var query = ""
    @State private var format: BookFormat = .all
    @State private var availableOnly = false

    private var results: [CatalogItem] { store.results(query: query, format: format, availableOnly: availableOnly) }

    var body: some View {
        NavigationStack {
            List {
                let available = results.filter(\.isAvailable)
                let waitlist = results.filter { !$0.isAvailable }
                if !available.isEmpty {
                    Section("Available now") {
                        ForEach(available) { row(for: $0) }
                    }
                }
                if !waitlist.isEmpty {
                    Section("Waitlist") {
                        ForEach(waitlist) { row(for: $0) }
                    }
                }
            }
            .overlay {
                if results.isEmpty {
                    if query.isEmpty {
                        ContentUnavailableView("Nothing matches these filters", systemImage: "line.3.horizontal.decrease.circle")
                    } else {
                        ContentUnavailableView.search(text: query)
                    }
                }
            }
            .navigationTitle("Catalog")
            .searchable(text: $query, prompt: "Title or author")
            .searchScopes($format, activation: .onSearchPresentation) {
                ForEach(BookFormat.allCases) { Text($0.rawValue).tag($0) }
            }
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Toggle(isOn: $availableOnly) {
                        Label("Available only", systemImage: "checkmark.circle")
                    }
                    .toggleStyle(.button)
                }
            }
            .navigationDestination(for: CatalogItem.ID.self) { id in
                if let item = store.items.first(where: { $0.id == id }) {
                    CatalogDetail(item: item, store: store)
                }
            }
            .safeAreaInset(edge: .bottom) {
                if let message = store.lastMessage {
                    Text(message)
                        .font(.subheadline.weight(.medium))
                        .padding(.horizontal, 16)
                        .padding(.vertical, 10)
                        .background(.regularMaterial, in: Capsule())
                        .padding(.bottom, 8)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                        .task(id: message) {
                            try? await Task.sleep(for: .seconds(2.5))
                            withAnimation { store.lastMessage = nil }
                        }
                }
            }
            .animation(.default, value: store.lastMessage)
        }
    }

    private func row(for item: CatalogItem) -> some View {
        NavigationLink(value: item.id) {
            CatalogRow(item: item, onHold: store.holds.contains(item.id))
        }
        .swipeActions(edge: .trailing) {
            Button {
                store.toggleHold(for: item)
            } label: {
                if store.holds.contains(item.id) {
                    Label("Cancel Hold", systemImage: "xmark.circle")
                } else {
                    Label("Place Hold", systemImage: "bookmark")
                }
            }
            .tint(store.holds.contains(item.id) ? Color.red : Color.indigo)
        }
        .contextMenu {
            Button(store.holds.contains(item.id) ? "Cancel Hold" : "Place Hold", systemImage: "bookmark") {
                store.toggleHold(for: item)
            }
            ShareLink(item: "\(item.title) by \(item.author)")
        }
    }
}

// MARK: - Subviews

struct BookCover: View {
    let item: CatalogItem
    var width: CGFloat = 48

    var body: some View {
        RoundedRectangle(cornerRadius: width * 0.1)
            .fill(LinearGradient(colors: [Color(hue: item.hue, saturation: 0.55, brightness: 0.85),
                                          Color(hue: item.hue, saturation: 0.75, brightness: 0.45)],
                                 startPoint: .top, endPoint: .bottom))
            .frame(width: width, height: width * 1.5)
            .overlay {
                Text(item.initials)
                    .font(.system(size: width * 0.35, weight: .bold, design: .serif))
                    .foregroundStyle(.white.opacity(0.9))
            }
            .overlay(alignment: .leading) {
                Rectangle().fill(.black.opacity(0.2)).frame(width: width * 0.08)
            }
            .accessibilityHidden(true)
    }
}

struct CatalogRow: View {
    let item: CatalogItem
    let onHold: Bool

    var body: some View {
        HStack(spacing: 14) {
            BookCover(item: item)
            VStack(alignment: .leading, spacing: 3) {
                Text(item.title).font(.headline)
                Text("\(item.author) · \(String(item.year))")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                HStack(spacing: 8) {
                    Label(item.format.rawValue, systemImage: item.format.symbol)
                    if item.isAvailable {
                        Text("\(item.available) of \(item.copies) in")
                            .foregroundStyle(.green)
                    } else {
                        Text("\(item.holdQueue) waiting")
                            .foregroundStyle(.orange)
                    }
                }
                .font(.caption)
            }
            Spacer(minLength: 0)
            if onHold {
                Image(systemName: "bookmark.fill")
                    .foregroundStyle(.indigo)
                    .accessibilityLabel("On hold")
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }
}

struct CatalogDetail: View {
    let item: CatalogItem
    let store: CatalogStore

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                BookCover(item: item, width: 140)
                    .shadow(radius: 12, y: 6)
                VStack(spacing: 4) {
                    Text(item.title).font(.title.bold()).multilineTextAlignment(.center)
                    Text(item.author).font(.title3).foregroundStyle(.secondary)
                }
                Button {
                    store.toggleHold(for: item)
                } label: {
                    Text(store.holds.contains(item.id) ? "Cancel Hold" : (item.isAvailable ? "Reserve for Pickup" : "Join Waitlist"))
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .tint(store.holds.contains(item.id) ? Color.red : Color.indigo)

                VStack(spacing: 0) {
                    LabeledContent("Format", value: item.format.rawValue)
                    Divider().padding(.vertical, 10)
                    LabeledContent("Branch", value: item.branch)
                    Divider().padding(.vertical, 10)
                    LabeledContent("Published", value: String(item.year))
                    Divider().padding(.vertical, 10)
                    LabeledContent("Copies", value: "\(item.available) available of \(item.copies)")
                }
                .padding()
                .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 14))

                Text(item.summary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding()
        }
        .navigationBarTitleDisplayMode(.inline)
    }
}

#Preview {
    LibraryCatalog()
}
