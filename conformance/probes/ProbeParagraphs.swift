import SwiftUI

/// Does a lone last word take the word before it along in a paragraph of three lines or more?
/// Every box is exactly as wide as its first line, the longest one, so that greedy breaking
/// leaves the last word alone.
struct ProbeParagraphs: View {
    private let first = "Some words go to the"
    private let middles = ["", "same line with some", "then this one is next"]
    private let ends = ["wrapping in narrow", "and here we go to"]
    private let lasts = ["x", "tap", "column.", "Fieldmark", "adjustments"]

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            ForEach([1, 2, 3], id: \.self) { count in
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(ends, id: \.self) { end in
                        ForEach(lasts, id: \.self) { last in
                            sample(count, end, last)
                        }
                    }
                }
            }
        }
        .font(.system(size: 9))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private func sample(_ count: Int, _ end: String, _ last: String) -> some View {
        let lines = [first] + (1..<count).map { middles[$0 % 2 + 1] }
        return Text(first)
            .fixedSize()
            .hidden()
            .padding(.trailing, 3)
            .frame(height: 60, alignment: .top)
            .overlay(alignment: .topLeading) {
                Text((lines + [end, last]).joined(separator: " "))
                    .fixedSize(horizontal: false, vertical: true)
                    .background(.orange.opacity(0.4))
            }
            .border(.gray.opacity(0.5))
    }
}

#Preview {
    ProbeParagraphs()
}
