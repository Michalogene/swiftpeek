import SwiftUI

struct ToolbarView: View {
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(1..<12) { i in
                        Text("Paragraph \(i)").accessibilityIdentifier("paragraph-\(i)")
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding()
            }
            .navigationTitle("Notes")
            .navigationBarTitleDisplayMode(.inline)
            .searchable(text: .constant(""), prompt: "Find a note")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") {}.accessibilityIdentifier("cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {}.accessibilityIdentifier("done")
                }
                ToolbarItemGroup(placement: .bottomBar) {
                    Button("Share", systemImage: "square.and.arrow.up") {}
                    Button("Delete", systemImage: "trash") {}
                }
            }
        }
    }
}

#Preview {
    ToolbarView()
}
