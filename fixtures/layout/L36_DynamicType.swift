import SwiftUI

/// Stage 13a: text styles, symbols and list rows at other Dynamic Type sizes, set with the
/// `dynamicTypeSize` modifier (fixed-size fonts do not grow).
struct DynamicTypeSample: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Large Title")
                .font(.largeTitle)
                .accessibilityIdentifier("large-title")
            Text("Headline")
                .font(.headline)
                .accessibilityIdentifier("headline")
            Text("Body text that is long enough to wrap onto more than one line here.")
                .accessibilityIdentifier("body")
            HStack {
                Image(systemName: "star.fill")
                    .accessibilityIdentifier("symbol")
                Text("Footnote")
                    .font(.footnote)
                    .accessibilityIdentifier("footnote")
            }
            Text("Caption 2")
                .font(.caption2)
                .accessibilityIdentifier("caption2")
            Text("Fixed 17 pt")
                .font(.system(size: 17))
                .accessibilityIdentifier("fixed")
        }
        .padding()
    }
}

struct DynamicTypeListSample: View {
    var body: some View {
        List {
            Section("Rows") {
                Text("Plain row")
                    .accessibilityIdentifier("row")
                Label("Label row", systemImage: "star")
                    .accessibilityIdentifier("label-row")
            }
        }
    }
}

#Preview("Accessibility 3") {
    DynamicTypeSample()
        .dynamicTypeSize(.accessibility3)
}

#Preview("Extra small") {
    DynamicTypeSample()
        .dynamicTypeSize(.xSmall)
}

#Preview("xxxLarge") {
    DynamicTypeSample()
        .dynamicTypeSize(.xxxLarge)
}

#Preview("List at xxLarge") {
    DynamicTypeListSample()
        .dynamicTypeSize(.xxLarge)
}
