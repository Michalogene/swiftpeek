import SwiftUI

struct MainTabView: View {
    enum TabID: Hashable {
        case home
        case search
        case inbox
        case profile
    }

    @State private var selection: TabID = .home
    @State private var unread = 3

    var body: some View {
        TabView(selection: $selection) {
            Tab("Home", systemImage: "house", value: TabID.home) {
                NavigationStack {
                    List(1...20, id: \.self) { index in
                        Text("Story \(index)")
                    }
                    .navigationTitle("Home")
                }
            }

            Tab("Search", systemImage: "magnifyingglass", value: TabID.search) {
                NavigationStack {
                    Text("Search for anything")
                        .foregroundStyle(.secondary)
                        .navigationTitle("Search")
                }
            }

            Tab("Inbox", systemImage: "tray", value: TabID.inbox) {
                NavigationStack {
                    VStack(spacing: 12) {
                        Text("\(unread) unread messages")
                        Button("Mark all as read") {
                            unread = 0
                        }
                        .disabled(unread == 0)
                    }
                    .navigationTitle("Inbox")
                }
            }
            .badge(unread)

            Tab("Profile", systemImage: "person.crop.circle", value: TabID.profile) {
                Text("Profile")
            }
        }
    }
}

#Preview {
    MainTabView()
}
