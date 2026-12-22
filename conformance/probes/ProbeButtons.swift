import SwiftUI

/// Which color does the label of a button take when a style is set outside it?
struct ProbeButtons: View {
    @State private var on = true
    @State private var off = false

    var body: some View {
        NavigationStack {
            List {
                Section("In a list") {
                    Button("default, green outside") {}.foregroundStyle(.green)
                    Button("delete, green outside", role: .destructive) {}.foregroundStyle(.green)
                    HStack {
                        Button("a borderless") {}.buttonStyle(.borderless).foregroundStyle(.green)
                        Button("b plain") {}.buttonStyle(.plain).foregroundStyle(.green)
                        Link("c link", destination: URL(string: "https://example.com")!)
                            .foregroundStyle(.green)
                    }
                }
                Section("Out of a list") {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        ProbeRow()
                    }
                }
                Section("Toggles") {
                    HStack {
                        Toggle("On", isOn: $on).toggleStyle(.button)
                        Toggle("Off", isOn: $off).toggleStyle(.button)
                        Toggle("Star", systemImage: "star", isOn: $off).toggleStyle(.button)
                    }
                }
            }
            .navigationTitle("Buttons")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Bar") {}.foregroundStyle(.green)
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Toggle(isOn: $off) { Label("Off", systemImage: "star") }.toggleStyle(.button)
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Toggle(isOn: $on) { Label("On", systemImage: "heart") }.toggleStyle(.button)
                }
                ToolbarItemGroup(placement: .bottomBar) {
                    Button {} label: { Label("Save draft", systemImage: "tray") }
                    Spacer()
                    Button {} label: {
                        Label("Send", systemImage: "paperplane").labelStyle(.titleAndIcon)
                    }
                    .buttonStyle(.borderedProminent)
                }
            }
        }
    }
}

struct ProbeRow: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            VStack(alignment: .leading) {
                Button("default inherited red") {}
                Link("link inherited red", destination: URL(string: "https://example.com")!)
                Button("prominent inherited red") {}.buttonStyle(.borderedProminent)
                Button("bordered inherited red") {}.buttonStyle(.bordered)
                Menu("menu inherited red") { Button("x") {} }
            }
            .foregroundStyle(.red)
            HStack {
                Button("prominent green") {}
                    .buttonStyle(.borderedProminent).foregroundStyle(.green)
                Button("bordered green") {}
                    .buttonStyle(.bordered).foregroundStyle(.green)
            }
            HStack {
                Button("white tint, black") {}
                    .buttonStyle(.borderedProminent).tint(.yellow).foregroundStyle(.black)
                Button("off green") {}
                    .buttonStyle(.borderedProminent).foregroundStyle(.green).disabled(true)
                Button("delete", role: .destructive) {}
                    .buttonStyle(.bordered).foregroundStyle(.green)
            }
        }
        .padding()
    }
}

#Preview {
    ProbeButtons()
}
