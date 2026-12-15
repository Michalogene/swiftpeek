import SwiftUI

/// Stage 12: how lazy containers and horizontal scroll views share a stack (the L25 rule).
/// Each preview isolates one hypothesis so the iOS Simulator references can confirm it.

private struct Carousel: View {
    let id: String

    var body: some View {
        ScrollView(.horizontal) {
            LazyHGrid(rows: [GridItem(.fixed(30)), GridItem(.fixed(30))], spacing: 10) {
                ForEach(0..<8) { i in
                    Capsule().fill(.orange).frame(width: 60)
                }
            }
            .accessibilityIdentifier("\(id)-grid")
        }
        .accessibilityIdentifier(id)
    }
}

/// The scroll view first, then a lazy grid and a text: all equally inflexible.
struct ScrollFirstView: View {
    var body: some View {
        VStack(spacing: 20) {
            Carousel(id: "scroll")
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                ForEach(0..<4) { i in
                    RoundedRectangle(cornerRadius: 8)
                        .fill(.blue.opacity(0.3))
                        .frame(height: 40)
                        .accessibilityIdentifier("cell-\(i)")
                }
            }
            Text("Footer")
                .accessibilityIdentifier("footer")
        }
        .padding()
    }
}

/// A single horizontal scroll view between two texts.
struct SingleScrollView: View {
    var body: some View {
        VStack(spacing: 20) {
            Text("Title")
                .accessibilityIdentifier("title")
            Carousel(id: "scroll")
            Text("Footer")
                .accessibilityIdentifier("footer")
        }
        .padding()
    }
}

/// Two scroll views and a text without spacing: the order in which equal children are served.
struct TiesView: View {
    var body: some View {
        VStack(spacing: 0) {
            Carousel(id: "scroll-a")
            Carousel(id: "scroll-b")
            Text("Last")
                .accessibilityIdentifier("last")
        }
    }
}

/// A greedy color and a scroll view.
struct ColorAndScrollView: View {
    var body: some View {
        VStack(spacing: 0) {
            Color.mint
                .accessibilityIdentifier("color")
            Carousel(id: "scroll")
        }
    }
}

/// Lazy stacks fill their cross axis; eager stacks hug their content.
struct LazyStacksView: View {
    var body: some View {
        VStack(spacing: 20) {
            LazyVStack(alignment: .leading) {
                Text("Lazy")
                    .accessibilityIdentifier("lazy-text")
            }
            .background(Color.yellow.opacity(0.3))
            .accessibilityIdentifier("lazy-vstack")
            VStack(alignment: .leading) {
                Text("Eager")
                    .accessibilityIdentifier("eager-text")
            }
            .background(Color.green.opacity(0.3))
            .accessibilityIdentifier("eager-vstack")
            LazyHStack {
                Text("Row")
                    .accessibilityIdentifier("lazy-row-text")
            }
            .frame(height: 80)
            .accessibilityIdentifier("lazy-hstack")
            LazyVGrid(columns: [GridItem(.fixed(60)), GridItem(.fixed(60))]) {
                ForEach(0..<2) { i in
                    Color.purple.frame(height: 30)
                        .accessibilityIdentifier("fixed-cell-\(i)")
                }
            }
            .accessibilityIdentifier("fixed-grid")
        }
        .padding()
    }
}

#Preview("Scroll first") {
    ScrollFirstView()
}

#Preview("Single scroll") {
    SingleScrollView()
}

#Preview("Ties") {
    TiesView()
}

#Preview("Color and scroll") {
    ColorAndScrollView()
}

#Preview("Lazy stacks") {
    LazyStacksView()
}
