import SwiftUI

/// Stage 12: `ViewThatFits` shows the first child whose ideal size fits, or the last one.
struct FitsView: View {
    var body: some View {
        VStack(spacing: 20) {
            ViewThatFits {
                // Too wide for 220 pt: never shown (no identifier, nothing to compare).
                HStack {
                    Text("A label that needs room")
                    Text("Second part")
                }
                VStack {
                    Text("A label that needs room")
                    Text("Second part")
                }
                .accessibilityIdentifier("narrow")
            }
            .frame(width: 220)
            .accessibilityIdentifier("first-fit")

            ViewThatFits(in: .horizontal) {
                Text("This text is far too long to fit on one line here")
                Text("Short")
                    .accessibilityIdentifier("short")
            }
            .frame(width: 150)

            ViewThatFits(in: .vertical) {
                Color.red
                    .frame(width: 120, height: 80)
                Color.orange
                    .frame(width: 120, height: 60)
                    .accessibilityIdentifier("last-resort")
            }
            .frame(height: 40)
            .accessibilityIdentifier("none-fits")

            ViewThatFits {
                Text("Fits")
                    .accessibilityIdentifier("fits")
                Text("Never shown")
            }
        }
        .padding()
    }
}

#Preview {
    FitsView()
}
