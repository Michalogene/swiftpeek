import SwiftUI

struct BaselinesView: View {
    var body: some View {
        VStack(spacing: 24) {
            HStack(alignment: .firstTextBaseline) {
                Text("42").font(.system(size: 56, weight: .bold)).accessibilityIdentifier("first-42")
                Text("points").font(.title3).accessibilityIdentifier("first-points")
                Text("today").font(.caption).accessibilityIdentifier("first-today")
            }
            .background(Color.yellow.opacity(0.3))
            .accessibilityIdentifier("first-baseline")
            HStack(alignment: .top) {
                Text("Top").font(.largeTitle).accessibilityIdentifier("top-big")
                Text("aligned").font(.footnote)
            }
            .background(Color.green.opacity(0.3))
            .accessibilityIdentifier("top-aligned")
            HStack(alignment: .bottom) {
                Text("Bottom").font(.largeTitle).accessibilityIdentifier("bottom-big")
                Text("aligned").font(.footnote)
            }
            .background(Color.blue.opacity(0.3))
            .accessibilityIdentifier("bottom-aligned")
            HStack(alignment: .lastTextBaseline) {
                Text("Two lines\nof text").font(.title).accessibilityIdentifier("last-two-lines")
                Text("last").font(.caption).accessibilityIdentifier("last-small")
            }
            .background(Color.pink.opacity(0.3))
            .accessibilityIdentifier("last-baseline")
        }
    }
}

#Preview {
    BaselinesView()
}
