import SwiftUI

/// Stage 19a: preferences and anchors, a named coordinate space, `visualEffect` and
/// `ModifiedContent`.
struct MeasuredWidthKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) {
        value = max(value, nextValue())
    }
}

struct ItemBoundsKey: PreferenceKey {
    static var defaultValue: [Anchor<CGRect>] = []
    static func reduce(value: inout [Anchor<CGRect>], nextValue: () -> [Anchor<CGRect>]) {
        value.append(contentsOf: nextValue())
    }
}

struct BadgeModifier: ViewModifier {
    func body(content: Content) -> some View {
        content
            .padding(8)
            .background(.yellow.opacity(0.4), in: RoundedRectangle(cornerRadius: 8))
    }
}

struct PreferencesView: View {
    @State private var measured: CGFloat = 0

    var body: some View {
        VStack(spacing: 24) {
            VStack(spacing: 6) {
                HStack(spacing: 10) {
                    Color.blue.frame(width: 90, height: 20)
                        .background(GeometryReader { p in
                            Color.clear.preference(key: MeasuredWidthKey.self, value: p.size.width)
                        })
                    Color.blue.frame(width: 130, height: 20)
                        .background(GeometryReader { p in
                            Color.clear.preference(key: MeasuredWidthKey.self, value: p.size.width)
                        })
                }
                Color.orange
                    .frame(width: measured, height: 10)
                    .accessibilityIdentifier("measured")
            }
            .onPreferenceChange(MeasuredWidthKey.self) { measured = $0 }
            HStack(spacing: 24) {
                ForEach(0..<3) { i in
                    Color.teal
                        .frame(width: CGFloat(40 + i * 20), height: 30)
                        .anchorPreference(key: ItemBoundsKey.self, value: .bounds) { [$0] }
                }
            }
            .overlayPreferenceValue(ItemBoundsKey.self) { anchors in
                GeometryReader { proxy in
                    ForEach(0..<anchors.count, id: \.self) { i in
                        let r = proxy[anchors[i]]
                        Rectangle()
                            .stroke(.red, lineWidth: 2)
                            .frame(width: r.width + 8, height: r.height + 8)
                            .accessibilityIdentifier("outline-\(i)")
                            .position(x: r.midX, y: r.midY)
                    }
                }
            }
            VStack {
                GeometryReader { g in
                    Color.pink.frame(width: g.frame(in: .named("box")).minY * 4, height: 10)
                        .accessibilityIdentifier("named-space")
                }
                .frame(width: 200, height: 10)
                .padding(.top, 15)
            }
            .coordinateSpace(name: "box")
            ModifiedContent(content: Color.purple.frame(width: 80, height: 30), modifier: BadgeModifier())
                .accessibilityIdentifier("modified-content")
            ScrollView(.horizontal) {
                HStack {
                    ForEach(0..<5) { i in
                        RoundedRectangle(cornerRadius: 12)
                            .fill(.indigo)
                            .frame(width: 100, height: 60)
                            .visualEffect { content, proxy in
                                content
                                    .scaleEffect(1 - proxy.frame(in: .scrollView).minX / 1000)
                                    .rotationEffect(.degrees(proxy.frame(in: .scrollView).minX / 30))
                            }
                    }
                }
                .padding(.horizontal)
            }
            .frame(height: 80)
            .accessibilityIdentifier("visual-effect")
        }
    }
}

#Preview {
    PreferencesView()
}
