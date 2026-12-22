import SwiftUI

/// Stage 19b: when a position given by the program moves a scroll view that has just appeared —
/// from the first value of a binding, from `onAppear`, from a task.

private struct Tiles: View {
    let name: String
    var body: some View {
        ForEach(0..<10) { i in
            RoundedRectangle(cornerRadius: 6)
                .fill(Color(hue: Double(i) / 10, saturation: 0.6, brightness: 0.9))
                .frame(width: 100, height: 30)
                .accessibilityIdentifier("\(name)-\(i)")
        }
    }
}

/// `scrollPosition(id:)` and `scrollPosition(_:)`.
struct BoundPositionsView: View {
    @State private var first: Int? = 5
    @State private var lazy: Int? = 5
    @State private var appeared: Int?
    @State private var awaited: Int?
    @State private var byID = ScrollPosition(id: 5)
    @State private var byIDLater = ScrollPosition(idType: Int.self)
    @State private var byX = ScrollPosition(x: 300)

    var body: some View {
        VStack(spacing: 10) {
            ScrollView(.horizontal) { HStack { Tiles(name: "first") }.scrollTargetLayout() }
                .scrollPosition(id: $first)
                .accessibilityIdentifier("first")
            ScrollView(.horizontal) { LazyHStack { Tiles(name: "lazy") }.scrollTargetLayout() }
                .scrollPosition(id: $lazy)
                .frame(height: 30)
                .accessibilityIdentifier("lazy")
            ScrollView(.horizontal) { HStack { Tiles(name: "appeared") }.scrollTargetLayout() }
                .scrollPosition(id: $appeared)
                .onAppear { appeared = 5 }
                .accessibilityIdentifier("appeared")
            ScrollView(.horizontal) { HStack { Tiles(name: "awaited") }.scrollTargetLayout() }
                .scrollPosition(id: $awaited)
                .task { awaited = 5 }
                .accessibilityIdentifier("awaited")
            ScrollView(.horizontal) { HStack { Tiles(name: "by-id") }.scrollTargetLayout() }
                .scrollPosition($byID)
                .accessibilityIdentifier("by-id")
            ScrollView(.horizontal) { HStack { Tiles(name: "by-id-later") }.scrollTargetLayout() }
                .scrollPosition($byIDLater)
                .onAppear { byIDLater.scrollTo(id: 5) }
                .accessibilityIdentifier("by-id-later")
            ScrollView(.horizontal) { HStack { Tiles(name: "by-x") }.scrollTargetLayout() }
                .scrollPosition($byX)
                .accessibilityIdentifier("by-x")
        }
    }
}

/// `ScrollViewProxy.scrollTo`.
struct ProxyPositionsView: View {
    var body: some View {
        VStack(spacing: 10) {
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { Tiles(name: "outside") } }
                    .onAppear { proxy.scrollTo(5) }
                    .accessibilityIdentifier("outside")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) {
                    HStack { Tiles(name: "inside") }
                        .onAppear { proxy.scrollTo(5, anchor: .leading) }
                }
                .accessibilityIdentifier("inside")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { LazyHStack { Tiles(name: "lazily") } }
                    .frame(height: 30)
                    .onAppear { proxy.scrollTo(5, anchor: .leading) }
                    .accessibilityIdentifier("lazily")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { Tiles(name: "task") } }
                    .task { proxy.scrollTo(5, anchor: .leading) }
                    .accessibilityIdentifier("task")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { Tiles(name: "queued") } }
                    .onAppear {
                        DispatchQueue.main.async { proxy.scrollTo(5, anchor: .center) }
                    }
                    .accessibilityIdentifier("queued")
            }
        }
    }
}

/// The same with explicit identities, and later than the first frame. The rows carry no
/// identifier: only the offsets of the scroll views count.
struct ExplicitPositionsView: View {
    @State private var first: Int? = 5
    @State private var later: Int?

    private func tile(_ i: Int) -> some View {
        RoundedRectangle(cornerRadius: 6)
            .fill(Color(hue: Double(i) / 10, saturation: 0.6, brightness: 0.9))
            .frame(width: 100, height: 30)
    }

    private func afterwards(_ action: @escaping () -> Void) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2, execute: action)
    }

    var body: some View {
        VStack(spacing: 10) {
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { ForEach(0..<10) { i in tile(i).id(i) } } }
                    .onAppear { proxy.scrollTo(5, anchor: .leading) }
                    .accessibilityIdentifier("id-appear")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { ForEach(0..<10) { i in tile(i) } } }
                    .onAppear { afterwards { proxy.scrollTo(5, anchor: .leading) } }
                    .accessibilityIdentifier("implicit-later")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { ForEach(0..<10) { i in tile(i).id(i) } } }
                    .onAppear { afterwards { proxy.scrollTo(5, anchor: .leading) } }
                    .accessibilityIdentifier("id-later")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { LazyHStack { ForEach(0..<10) { i in tile(i) } } }
                    .frame(height: 30)
                    .onAppear { afterwards { proxy.scrollTo(5, anchor: .leading) } }
                    .accessibilityIdentifier("lazy-later")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { Tiles(name: "probed") } }
                    .onAppear { afterwards { proxy.scrollTo(5, anchor: .leading) } }
                    .accessibilityIdentifier("probed")
            }
            ScrollView(.horizontal) {
                HStack { ForEach(0..<10) { i in tile(i).id(i) } }.scrollTargetLayout()
            }
            .scrollPosition(id: $first)
            .accessibilityIdentifier("bound-first")
            ScrollView(.horizontal) {
                HStack { ForEach(0..<10) { i in tile(i).id(i) } }.scrollTargetLayout()
            }
            .scrollPosition(id: $later)
            .onAppear { afterwards { later = 5 } }
            .accessibilityIdentifier("bound-later")
        }
    }
}

private struct Item: Identifiable {
    let id: Int
}

/// Rows of data, without an explicit `id`.
struct DataPositionsView: View {
    private let items = (0..<10).map { Item(id: $0) }
    @State private var first: Int? = 5
    @State private var appeared: Int?
    @State private var byID = ScrollPosition(id: 5)
    @State private var byIDLater = ScrollPosition(idType: Int.self)

    private func tile(_ name: String, _ i: Int) -> some View {
        RoundedRectangle(cornerRadius: 6)
            .fill(Color(hue: Double(i) / 10, saturation: 0.6, brightness: 0.9))
            .frame(width: 100, height: 30)
            .accessibilityIdentifier("\(name)-\(i)")
    }

    private func rows(_ name: String) -> some View {
        HStack { ForEach(items) { tile(name, $0.id) } }.scrollTargetLayout()
    }

    var body: some View {
        VStack(spacing: 10) {
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { rows("items") }
                    .onAppear { proxy.scrollTo(5, anchor: .leading) }
                    .accessibilityIdentifier("items")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal) { HStack { ForEach(0..<10, id: \.self) { tile("self", $0) } } }
                    .onAppear { proxy.scrollTo(5, anchor: .leading) }
                    .accessibilityIdentifier("self")
            }
            ScrollView(.horizontal) { rows("item-first") }
                .scrollPosition(id: $first)
                .accessibilityIdentifier("item-first")
            ScrollView(.horizontal) { rows("item-appeared") }
                .scrollPosition(id: $appeared)
                .onAppear { appeared = 5 }
                .accessibilityIdentifier("item-appeared")
            ScrollView(.horizontal) { rows("item-by-id") }
                .scrollPosition($byID)
                .accessibilityIdentifier("item-by-id")
            ScrollView(.horizontal) { rows("item-by-id-later") }
                .scrollPosition($byIDLater)
                .onAppear { byIDLater.scrollTo(id: 5) }
                .accessibilityIdentifier("item-by-id-later")
        }
    }
}

#Preview("bound") { BoundPositionsView() }
#Preview("proxy") { ProxyPositionsView() }
#Preview("explicit") { ExplicitPositionsView() }
#Preview("data") { DataPositionsView() }
