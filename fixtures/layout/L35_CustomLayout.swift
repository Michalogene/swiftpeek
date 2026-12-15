import SwiftUI

/// Stage 12: custom layouts — a flow layout, an equal-width row (Apple's sample pattern) and
/// `AnyLayout` around a built-in layout.
struct FlowLayout: Layout {
    var spacing: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? 300
        var x: CGFloat = 0
        var y: CGFloat = 0
        var rowHeight: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x + size.width > width && x > 0 {
                x = 0
                y += rowHeight + spacing
                rowHeight = 0
            }
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
        }
        return CGSize(width: width, height: y + rowHeight)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        var y = bounds.minY
        var rowHeight: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x + size.width > bounds.maxX && x > bounds.minX {
                x = bounds.minX
                y += rowHeight + spacing
                rowHeight = 0
            }
            subview.place(at: CGPoint(x: x, y: y), anchor: .topLeading, proposal: .unspecified)
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
        }
    }
}

struct EqualWidthHStack: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let widest = sizes.map { $0.width }.max() ?? 0
        let tallest = sizes.map { $0.height }.max() ?? 0
        let spacing = CGFloat(max(subviews.count - 1, 0)) * 10
        return CGSize(width: widest * CGFloat(subviews.count) + spacing, height: tallest)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let widest = sizes.map { $0.width }.max() ?? 0
        var x = bounds.minX + widest / 2
        for subview in subviews {
            subview.place(
                at: CGPoint(x: x, y: bounds.midY),
                anchor: .center,
                proposal: ProposedViewSize(width: widest, height: bounds.height)
            )
            x += widest + 10
        }
    }
}

struct LayoutsView: View {
    let tags = ["Swift", "SwiftUI", "Rust", "Windows", "Layout", "Preview", "MCP"]

    var body: some View {
        VStack(spacing: 24) {
            FlowLayout(spacing: 6) {
                ForEach(tags, id: \.self) { tag in
                    Text(tag)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(Capsule().fill(.blue.opacity(0.2)))
                        .accessibilityIdentifier("tag-\(tag)")
                }
            }
            .accessibilityIdentifier("flow")

            EqualWidthHStack {
                Text("One")
                    .frame(maxWidth: .infinity)
                    .background(Color.green.opacity(0.3))
                    .accessibilityIdentifier("equal-0")
                Text("Three")
                    .frame(maxWidth: .infinity)
                    .background(Color.green.opacity(0.3))
                    .accessibilityIdentifier("equal-1")
                Text("Seventeen")
                    .frame(maxWidth: .infinity)
                    .background(Color.green.opacity(0.3))
                    .accessibilityIdentifier("equal-2")
            }
            .accessibilityIdentifier("equal")

            AnyLayout(HStackLayout(spacing: 12)) {
                Text("Any")
                    .accessibilityIdentifier("any-0")
                Text("Layout")
                    .accessibilityIdentifier("any-1")
            }
            .accessibilityIdentifier("any")
        }
        .padding()
    }
}

#Preview {
    LayoutsView()
}
