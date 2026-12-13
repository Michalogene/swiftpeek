import SwiftUI

/// Reported: a line cut by `.lineLimit(1)` (info), a paragraph in a frame too short for it
/// (warning), a label cut by `.clipped()` (warning).
struct TruncatedView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text("This sentence is much too long to fit on a single line of the screen")
                .lineLimit(1)
                .accessibilityIdentifier("line-limit")
            Text("A paragraph that needs two or three lines but only gets a short frame")
                .frame(width: 160, height: 20)
                .accessibilityIdentifier("short-frame")
            Text("Clipped label")
                .fixedSize()
                .frame(width: 50, alignment: .leading)
                .clipped()
                .accessibilityIdentifier("clipped")
        }
        .padding()
    }
}

#Preview {
    TruncatedView()
}
