import SwiftUI

struct TabsView: View {
    @State private var tab = 1

    var body: some View {
        TabView(selection: $tab) {
            Text("Home")
                .tabItem { Label("Home", systemImage: "house") }
                .tag(0)
            VStack(spacing: 16) {
                ContentUnavailableView("No Results", systemImage: "magnifyingglass",
                                       description: Text("Try a different search."))
                    .accessibilityIdentifier("unavailable")
                GroupBox("Storage") {
                    ProgressView(value: 0.8)
                }
                .accessibilityIdentifier("group-box")
            }
            .padding()
            .tabItem { Label("Search", systemImage: "magnifyingglass") }
            .tag(1)
            Text("Profile")
                .tabItem { Label("Profile", systemImage: "person.crop.circle") }
                .badge(2)
                .tag(2)
        }
    }
}

#Preview {
    TabsView()
}
