import SwiftUI

struct PlainListView: View {
    var body: some View {
        List {
            Section("Recent") {
                Label("Inbox", systemImage: "tray")
                    .badge(4)
                    .accessibilityIdentifier("inbox")
                Label("Drafts", systemImage: "doc").accessibilityIdentifier("drafts")
                Text("Hidden separator below")
                    .listRowSeparator(.hidden)
                    .accessibilityIdentifier("hidden-separator")
                Text("Custom background")
                    .listRowBackground(Color.yellow.opacity(0.3))
                    .accessibilityIdentifier("custom-background")
            }
            NavigationLink("Settings") {
                Text("Detail")
            }
        }
        .listStyle(.plain)
    }
}

#Preview {
    PlainListView()
}
