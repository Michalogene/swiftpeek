import SwiftUI

// Stage 13c: the iOS 26 (Liquid Glass) chrome in two screens, rendered on the iPhone 17 Pro
// by the runtime's theme goldens. It mirrors the conformance harness's control gallery and
// navigation gallery (conformance/harness), whose iOS 26.2 screenshots the theme was read
// from. Not in `fixtures/layout`: the glass styles do not compile with the iOS 18 SDK.

struct ControlGallery: View {
    @State private var on = true
    @State private var value = 0.4
    @State private var count = 3
    @State private var segment = 0
    @State private var text = "Text"

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Button("Plain") {}.accessibilityIdentifier("g.plain")
                Button("Bordered") {}.buttonStyle(.bordered).accessibilityIdentifier("g.bordered")
                Button("Prominent") {}.buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("g.prominent")
            }
            HStack(spacing: 8) {
                glassButtons
            }
            HStack(spacing: 8) {
                Button("Small") {}.buttonStyle(.bordered).controlSize(.small)
                    .accessibilityIdentifier("g.small")
                Button("Large") {}.buttonStyle(.borderedProminent).controlSize(.large)
                    .accessibilityIdentifier("g.large")
                Button("Capsule") {}.buttonStyle(.bordered).buttonBorderShape(.capsule)
                    .accessibilityIdentifier("g.capsule")
            }
            Toggle("Toggle", isOn: $on).accessibilityIdentifier("g.toggle")
            Slider(value: $value).accessibilityIdentifier("g.slider")
            Stepper("Stepper \(count)", value: $count).accessibilityIdentifier("g.stepper")
            Picker("Segments", selection: $segment) {
                Text("One").tag(0)
                Text("Two").tag(1)
                Text("Three").tag(2)
            }
            .pickerStyle(.segmented)
            .accessibilityIdentifier("g.segmented")
            TextField("Field", text: $text).textFieldStyle(.roundedBorder)
                .accessibilityIdentifier("g.field")
            ProgressView(value: 0.6).accessibilityIdentifier("g.progress")
            Menu("Menu") {
                Button("Item") {}
            }
            .accessibilityIdentifier("g.menu")
        }
        .padding()
    }

    /// The iOS 26 glass styles.
    @ViewBuilder private var glassButtons: some View {
        Button("Glass") {}.buttonStyle(.glass).accessibilityIdentifier("g.glass")
        Button("Glass prominent") {}.buttonStyle(.glassProminent)
            .accessibilityIdentifier("g.glassProminent")
        Text("Effect").padding().glassEffect().accessibilityIdentifier("g.glassEffect")
    }
}

/// A tab view whose first tab is a navigation stack with a large title, a search field, an
/// inset grouped list and toolbar items: the iOS 26 chrome in one screen.
struct NavigationGallery: View {
    @State private var query = ""

    var body: some View {
        TabView {
            NavigationStack {
                List {
                    Section("Section") {
                        Text("Row one").accessibilityIdentifier("n.row1")
                        Text("Row two")
                        Toggle("Switch", isOn: .constant(true))
                    }
                    Section {
                        Label("Label", systemImage: "star")
                        NavigationLink("Link") { Text("Detail") }
                    }
                }
                .listStyle(.insetGrouped)
                .navigationTitle("Title")
                .searchable(text: $query)
                .toolbar {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button("Edit") {}.accessibilityIdentifier("n.edit")
                    }
                    ToolbarItem(placement: .topBarLeading) {
                        Button {
                        } label: {
                            Image(systemName: "plus")
                        }
                        .accessibilityIdentifier("n.plus")
                    }
                    ToolbarItem(placement: .bottomBar) {
                        Button("Bottom") {}.accessibilityIdentifier("n.bottom")
                    }
                }
            }
            .tabItem { Label("Home", systemImage: "house") }
            Text("Second")
                .tabItem { Label("Settings", systemImage: "gearshape") }
            Text("Third")
                .tabItem { Label("Profile", systemImage: "person") }
        }
    }
}

#Preview("Controls") { ControlGallery() }

#Preview("Navigation") { NavigationGallery() }
