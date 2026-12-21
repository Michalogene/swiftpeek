import SwiftUI
import UIKit

/// Stage 19a: values that come through UIKit and Foundation — `UIColor`, `UIFont`, `UIImage`,
/// `AttributedString` — and `Color.resolve`, `AnyShapeStyle`, `backgroundStyle`,
/// `contentMargins`, `layoutValue` and `ContainerRelativeShape`.
struct RankKey: LayoutValueKey {
    static let defaultValue: Int = 0
}

struct RankedStack: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        CGSize(width: 220, height: CGFloat(subviews.count) * 30)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let ranked = subviews.sorted { $0[RankKey.self] < $1[RankKey.self] }
        for (i, subview) in ranked.enumerated() {
            subview.place(
                at: CGPoint(x: bounds.minX, y: bounds.minY + CGFloat(i) * 30),
                proposal: ProposedViewSize(width: 220, height: 26)
            )
        }
    }
}

extension UIColor {
    static let brandRed = UIColor(red: 0.9, green: 0.3, blue: 0.2, alpha: 1)
    static let adaptiveAccent = UIColor { traits in
        traits.userInterfaceStyle == .dark ? .systemYellow : .systemPurple
    }
}

struct UIKitValuesView: View {
    var title: AttributedString {
        var a = AttributedString("Attributed")
        a.foregroundColor = .orange
        a.font = .headline
        return a
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Color(uiColor: .brandRed).frame(width: 40, height: 40)
                    Color(.adaptiveAccent).frame(width: 40, height: 40)
                    Color(UIColor(white: 0, alpha: 0.5)).frame(width: 40, height: 40)
                    Color(UIColor.systemBlue.withAlphaComponent(0.4)).frame(width: 40, height: 40)
                    Rectangle()
                        .fill(Color(Color.red.resolve(in: EnvironmentValues())))
                        .frame(width: 40, height: 40)
                    Rectangle()
                        .fill(AnyShapeStyle(Color.mint))
                        .frame(width: 40, height: 40)
                }
                .accessibilityIdentifier("swatches")
                Text("Title font").font(Font(UIFont.preferredFont(forTextStyle: .title1)))
                Text("Bold 20").font(Font(UIFont.boldSystemFont(ofSize: 20)))
                Text(title)
                Image(uiImage: UIImage(systemName: "star.fill")!)
                    .accessibilityIdentifier("ui-image")
                RankedStack {
                    Color.red.layoutValue(key: RankKey.self, value: 2)
                    Color.green.layoutValue(key: RankKey.self, value: 1)
                    Color.blue
                }
                .accessibilityIdentifier("ranked")
                ZStack {
                    ContainerRelativeShape()
                        .fill(.green)
                        .padding(8)
                        .accessibilityIdentifier("relative")
                }
                .frame(width: 160, height: 60)
                .background(.gray.opacity(0.3), in: RoundedRectangle(cornerRadius: 20))
                .containerShape(RoundedRectangle(cornerRadius: 20))
                Color.clear
                    .frame(width: 100, height: 30)
                    .background()
                    .backgroundStyle(.yellow)
                    .accessibilityIdentifier("background-style")
            }
        }
        .contentMargins(30)
        .accessibilityIdentifier("scroll")
    }
}

#Preview {
    UIKitValuesView()
}
