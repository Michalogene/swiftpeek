import SwiftUI

/// Row heights, insets, headers and footers of an inset-grouped list.
struct InsetGroupedListView: View {
    var body: some View {
        List {
            Section {
                Text("Plain row")
                    .accessibilityIdentifier("plain")
                Label("Label row", systemImage: "star")
                    .accessibilityIdentifier("label")
                HStack {
                    Text("Leading")
                    Spacer()
                    Text("Value")
                        .foregroundStyle(.secondary)
                }
                .accessibilityIdentifier("value-row")
                Color.yellow.opacity(0.3)
                    .accessibilityIdentifier("fill")
            } header: {
                Text("Header")
                    .accessibilityIdentifier("header")
            } footer: {
                Text("A footer under the first section.")
                    .accessibilityIdentifier("footer")
            }
            Section("Second") {
                Text("A row with enough text to wrap onto a second line of the list")
                    .accessibilityIdentifier("wrapped")
                Toggle("Toggle", isOn: .constant(true))
                    .accessibilityIdentifier("toggle")
            }
        }
        .listStyle(.insetGrouped)
    }
}

#Preview {
    InsetGroupedListView()
}
