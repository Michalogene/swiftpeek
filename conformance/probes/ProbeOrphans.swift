import SwiftUI

/// When does the word before a lone last word go down with it? Every text is exactly as wide as
/// its words without the last one, so that the last word is alone unless that rule moves another.
/// The dark appearance shows other first words.
struct ProbeOrphans: View {
    @Environment(\.colorScheme) private var scheme

    private let words = ["to", "one", "DNG", "door", "green", "narrow", "beautiful"]
    private let lasts = ["x", "tap", "paper", "column.", "Fieldmark", "adjustments", "congratulations"]
    private let heads = ["Go", "Welcome", "Some more words that go"]

    var body: some View {
        HStack(alignment: .top, spacing: 6) {
            if scheme == .dark {
                ForEach(heads, id: \.self) { head in
                    VStack(alignment: .leading, spacing: 3) {
                        ForEach(["to", "DNG", "narrow", "beautiful"], id: \.self) { word in
                            ForEach(["x", "tap", "column.", "adjustments"], id: \.self) { last in
                                sample("\(head) \(word)", last)
                            }
                        }
                    }
                }
            } else {
                ForEach([0, 1, 2], id: \.self) { column in
                    VStack(alignment: .leading, spacing: 3) {
                        ForEach(Array(words.enumerated()), id: \.offset) { i, word in
                            ForEach(Array(lasts.enumerated()), id: \.offset) { j, last in
                                if (i * lasts.count + j) / 17 == column {
                                    sample("Some words go \(word)", last)
                                }
                            }
                        }
                    }
                }
            }
        }
        .font(.system(size: 10))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private func sample(_ first: String, _ last: String) -> some View {
        Text(first)
            .fixedSize()
            .hidden()
            .padding(.trailing, 1)
            .frame(height: 37, alignment: .top)
            .overlay(alignment: .topLeading) {
                Text("\(first) \(last)")
                    .fixedSize(horizontal: false, vertical: true)
                    .background(.orange.opacity(0.4))
            }
            .border(.gray.opacity(0.5))
    }
}

#Preview {
    ProbeOrphans()
}
