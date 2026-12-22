import SwiftUI

/// When does the word before a lone last word go down with it? Each text has the width of its
/// first line in the box above it, so that the last word is always alone without that rule.
struct ProbeOrphans: View {
    private struct Case: Identifiable {
        let head: String
        let word: String
        let last: String
        var id: String { head + word + last }
    }

    private let cases: [Case] = [
        "a", "to", "one", "DNG", "WWW", "red", "door", "with", "green", "narrow", "beautiful",
    ].map { Case(head: "Some words go", word: $0, last: "adjustments") }
    private let ends: [Case] = ["x", "tap", "tape", "paper", "column.", "Fieldmark"]
        .flatMap { last in
            ["to", "door", "narrow"].map { Case(head: "Some words go", word: $0, last: last) }
        }

    var body: some View {
        ScrollView {
            HStack(alignment: .top, spacing: 6) {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(cases) { sample($0) }
                }
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(ends.prefix(11)) { sample($0) }
                }
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(ends.dropFirst(11)) { sample($0) }
                }
            }
            .font(.system(size: 10))
        }
    }

    private func sample(_ c: Case) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Color.clear.frame(height: 1)
            Text("\(c.head) \(c.word) \(c.last)")
                .fixedSize(horizontal: false, vertical: true)
                .background(.yellow.opacity(0.4))
        }
        .frame(width: 61 + CGFloat(c.word.count) * 6.6 + 4, alignment: .leading)
        .border(.gray.opacity(0.4))
        .frame(height: 50, alignment: .top)
    }
}

#Preview {
    ProbeOrphans()
}
