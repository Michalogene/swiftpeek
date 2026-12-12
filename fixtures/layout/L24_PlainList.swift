import SwiftUI

struct PlainListView: View {
    var body: some View {
        List {
            Section("Recent") {
                Label("Inbox", systemImage: "tray")
                    .badge(4)
                Label("Drafts", systemImage: "doc")
                Text("Hidden separator below")
                    .listRowSeparator(.hidden)
                Text("Custom background")
                    .listRowBackground(Color.yellow.opacity(0.3))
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
