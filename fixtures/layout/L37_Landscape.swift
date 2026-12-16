import SwiftUI

/// Stage 13a: the device in landscape (top on the left): side safe areas, the compact
/// navigation bar without a large title, an inset-grouped list and a compact tab bar.
struct LandscapeListView: View {
    var body: some View {
        NavigationStack {
            List {
                Section("Section") {
                    Text("First row")
                        .accessibilityIdentifier("first")
                    Text("Second row")
                        .accessibilityIdentifier("second")
                }
            }
            .navigationTitle("Landscape")
        }
    }
}

struct LandscapeEdgesView: View {
    var body: some View {
        VStack(alignment: .leading) {
            Text("Top leading")
                .accessibilityIdentifier("top-leading")
            Spacer()
            HStack {
                Color.orange
                    .frame(height: 40)
                    .accessibilityIdentifier("bar")
                Text("Trailing")
                    .accessibilityIdentifier("trailing")
            }
        }
        .accessibilityIdentifier("safe")
    }
}

struct LandscapeTabsView: View {
    var body: some View {
        TabView {
            Text("Home")
                .accessibilityIdentifier("home")
                .tabItem { Label("Home", systemImage: "house") }
            Text("Settings")
                .tabItem { Label("Settings", systemImage: "gearshape") }
        }
    }
}

#Preview("List") {
    LandscapeListView()
}

#Preview("Edges") {
    LandscapeEdgesView()
}

#Preview("Tabs") {
    LandscapeTabsView()
}
