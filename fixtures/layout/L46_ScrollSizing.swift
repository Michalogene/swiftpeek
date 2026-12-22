import SwiftUI

/// Stage 19b: the size of a scroll view across its axis (it hugs its content), what
/// `contentMargins` adds to it, where `defaultScrollAnchor` puts short content, and the frames
/// that come from the container (`containerRelativeFrame`, `safeAreaPadding`).

private struct Block: View {
    let id: String
    var width: CGFloat = 100
    var height: CGFloat = 20

    var body: some View {
        Color.orange
            .frame(width: width, height: height)
            .accessibilityIdentifier("\(id)-content")
    }
}

/// Vertical scroll views with a narrow content, without margins and with several margins.
struct NarrowScrollsView: View {
    var body: some View {
        VStack(spacing: 10) {
            ScrollView { Block(id: "plain") }
                .accessibilityIdentifier("plain")
                .frame(height: 50)
            ScrollView { Block(id: "all") }
                .contentMargins(20, for: .scrollContent)
                .accessibilityIdentifier("all")
                .frame(height: 70)
            ScrollView { Block(id: "sides") }
                .contentMargins(.horizontal, 30, for: .scrollContent)
                .accessibilityIdentifier("sides")
                .frame(height: 50)
            ScrollView { Block(id: "leading") }
                .contentMargins(.leading, 40, for: .scrollContent)
                .accessibilityIdentifier("leading")
                .frame(height: 50)
            ScrollView { Block(id: "top") }
                .contentMargins(.top, 15, for: .scrollContent)
                .accessibilityIdentifier("top")
                .frame(height: 50)
            ScrollView { Block(id: "indicators") }
                .contentMargins(20, for: .scrollIndicators)
                .accessibilityIdentifier("indicators")
                .frame(height: 50)
            ScrollView { Block(id: "automatic") }
                .contentMargins(20)
                .accessibilityIdentifier("automatic")
                .frame(height: 70)
        }
        .background(.gray.opacity(0.2))
    }
}

/// Contents that fill the width, that are wider than the screen, and that wrap.
struct WideScrollsView: View {
    var body: some View {
        VStack(spacing: 10) {
            ScrollView {
                Color.orange.frame(height: 20).frame(maxWidth: .infinity)
                    .accessibilityIdentifier("fill-content")
            }
            .contentMargins(.horizontal, 25, for: .scrollContent)
            .accessibilityIdentifier("fill")
            .frame(height: 50)
            ScrollView { Block(id: "wide", width: 500) }
                .accessibilityIdentifier("wide")
                .frame(height: 50)
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    Color.green.frame(width: 60, height: 10)
                    Color.blue.frame(width: 140, height: 10)
                }
                .accessibilityIdentifier("stack-content")
            }
            .accessibilityIdentifier("stack")
            .frame(height: 50)
            HStack(spacing: 10) {
                ScrollView { Block(id: "left", width: 60) }
                    .accessibilityIdentifier("left")
                Color.purple.frame(height: 30)
                    .accessibilityIdentifier("rest")
            }
            .frame(height: 50)
            VStack {
                ScrollView { Block(id: "inherited") }
                    .accessibilityIdentifier("inherited")
            }
            .contentMargins(20, for: .scrollContent)
            .frame(height: 70)
        }
    }
}

/// Horizontal scroll views and scroll views that scroll both ways.
struct HorizontalScrollsView: View {
    var body: some View {
        VStack(spacing: 10) {
            ScrollView(.horizontal) { Block(id: "row") }
                .accessibilityIdentifier("row")
            ScrollView(.horizontal) { Block(id: "row-all") }
                .contentMargins(20, for: .scrollContent)
                .accessibilityIdentifier("row-all")
            ScrollView(.horizontal) { Block(id: "row-top") }
                .contentMargins(.top, 15, for: .scrollContent)
                .accessibilityIdentifier("row-top")
            ScrollView([.horizontal, .vertical]) { Block(id: "both") }
                .accessibilityIdentifier("both")
                .frame(height: 60)
            ScrollView([.horizontal, .vertical]) { Block(id: "both-all") }
                .contentMargins(20, for: .scrollContent)
                .accessibilityIdentifier("both-all")
                .frame(height: 80)
        }
    }
}

/// `defaultScrollAnchor` with a content shorter and longer than the view.
struct ScrollAnchorsView: View {
    var body: some View {
        VStack(spacing: 10) {
            ScrollView { Block(id: "short-bottom") }
                .defaultScrollAnchor(.bottom)
                .accessibilityIdentifier("short-bottom")
                .frame(height: 60)
            ScrollView { Block(id: "short-center") }
                .defaultScrollAnchor(.center)
                .accessibilityIdentifier("short-center")
                .frame(height: 60)
            ScrollView { Block(id: "long-bottom", height: 200) }
                .defaultScrollAnchor(.bottom)
                .accessibilityIdentifier("long-bottom")
                .frame(height: 60)
            ScrollView { Block(id: "long-center", height: 200) }
                .defaultScrollAnchor(.center)
                .accessibilityIdentifier("long-center")
                .frame(height: 60)
            ScrollView(.horizontal) { Block(id: "row-trailing", width: 900) }
                .defaultScrollAnchor(.trailing)
                .accessibilityIdentifier("row-trailing")
            ScrollView(.horizontal) { Block(id: "row-short") }
                .defaultScrollAnchor(.trailing)
                .accessibilityIdentifier("row-short")
        }
    }
}

/// Frames relative to the scroll view, with and without margins, and `safeAreaPadding`.
struct RelativeFramesView: View {
    var body: some View {
        VStack(spacing: 10) {
            ScrollView(.horizontal) {
                HStack(spacing: 10) {
                    ForEach(0..<3) { i in
                        Color.blue.frame(height: 30)
                            .containerRelativeFrame(.horizontal)
                            .accessibilityIdentifier("full-\(i)")
                    }
                }
            }
            .accessibilityIdentifier("full")
            ScrollView(.horizontal) {
                HStack(spacing: 10) {
                    ForEach(0..<3) { i in
                        Color.green.frame(height: 30)
                            .containerRelativeFrame(.horizontal)
                            .accessibilityIdentifier("margins-\(i)")
                    }
                }
            }
            .contentMargins(.horizontal, 30, for: .scrollContent)
            .accessibilityIdentifier("margins")
            ScrollView(.horizontal) {
                HStack(spacing: 10) {
                    ForEach(0..<5) { i in
                        Color.red.frame(height: 30)
                            .containerRelativeFrame(.horizontal, count: 3, span: 1, spacing: 10)
                            .accessibilityIdentifier("third-\(i)")
                    }
                }
            }
            .safeAreaPadding(.horizontal, 20)
            .accessibilityIdentifier("third")
            Color.purple.frame(height: 30)
                .containerRelativeFrame(.horizontal) { length, _ in length * 0.6 }
                .accessibilityIdentifier("screen")
            Color.teal.frame(width: 80, height: 30)
                .safeAreaPadding(12)
                .accessibilityIdentifier("padded")
        }
    }
}

// Content that ignores the safe area reaches under the navigation bar.
struct UnderTheBarView: View {
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 0) {
                    Color.orange.frame(height: 200).accessibilityIdentifier("hero")
                    Color.blue.frame(height: 60).accessibilityIdentifier("below")
                }
            }
            .ignoresSafeArea(edges: .top)
            .accessibilityIdentifier("scroll")
            .navigationTitle("Details")
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}

// A page-style `TabView` takes what the flexible header leaves, whatever its pages need.
struct PagesView: View {
    @State private var page = 0

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Color.red.frame(width: 44).accessibilityIdentifier("flexible")
                Spacer()
            }
            TabView(selection: $page) {
                Color.yellow.frame(width: 120, height: 700)
                    .accessibilityIdentifier("tall")
                    .tag(0)
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .accessibilityIdentifier("pages")
            Color.green.frame(height: 50).accessibilityIdentifier("footer")
        }
    }
}

#Preview("narrow") { NarrowScrollsView() }
#Preview("wide") { WideScrollsView() }
#Preview("horizontal") { HorizontalScrollsView() }
#Preview("anchors") { ScrollAnchorsView() }
#Preview("relative") { RelativeFramesView() }
#Preview("bar") { UnderTheBarView() }
#Preview("pages") { PagesView() }
