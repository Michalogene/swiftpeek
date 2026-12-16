// SwiftPeek differential conformance harness: frame probes and the fixture registry types.
// The fixtures are compiled into this app by `cargo xtask conformance prepare`, which writes
// `Generated/` (see conformance/README.md).

import SwiftUI
import UIKit

/// One preview of a fixture.
struct ConformanceFixture {
    /// Path under `fixtures/`.
    let file: String
    /// Index of the preview in the file.
    let preview: Int
    /// Preview label.
    let label: String
    /// Rendered in dark mode (file names containing "Dark", like SwiftPeek's goldens).
    let dark: Bool
    /// Rendered in landscape, top of the device on the left (file names containing
    /// "Landscape").
    let landscape: Bool
    /// The preview's content, as written in `#Preview { … }`.
    let make: @MainActor () -> AnyView
}

/// Generated members: one per preview (`Generated/Fixture_*.swift`) and `all`
/// (`Generated/ConformanceFixtureList.swift`).
enum ConformanceFixtures {}

/// The root of a preview.
struct ConformancePreviewRoot<Content: View>: View {
    let content: Content

    init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    var body: some View {
        content
    }
}

extension View {
    /// `.accessibilityIdentifier(id)` that also records the view's global frame. The
    /// generator puts it in place of every `.accessibilityIdentifier(` of the fixtures.
    func conformanceIdentifier(_ id: String) -> some View {
        accessibilityIdentifier(id).modifier(FrameProbe(id: id))
    }
}

/// Records the global frame of the view it modifies, through a background geometry reader
/// (layout-neutral: a background takes the size of its base).
struct FrameProbe: ViewModifier {
    let id: String
    @State private var token = UUID()
    /// The fixture this probe was created for: a view of an earlier fixture that is still
    /// on screen (a sheet being dismissed) must not record into the current one.
    @State private var generation = FrameRecorder.generation

    func body(content: Content) -> some View {
        content.background(
            GeometryReader { proxy in
                let frame = proxy.frame(in: .global)
                Color.clear
                    .onAppear {
                        FrameRecorder.shared.record(
                            id: id, token: token, generation: generation, frame: frame)
                    }
                    .onChange(of: frame) { _, newFrame in
                        FrameRecorder.shared.record(
                            id: id, token: token, generation: generation, frame: newFrame)
                    }
            }
        )
    }
}

/// The frames recorded for the current fixture: one per probe instance (an identifier inside
/// a `ForEach` has several).
@MainActor
final class FrameRecorder {
    static let shared = FrameRecorder()

    /// The current fixture, read by probes when they are created. Written only on the main
    /// thread by `reset()`.
    nonisolated(unsafe) static var generation = 0

    private var frames: [String: [UUID: CGRect]] = [:]

    func reset() {
        frames = [:]
        Self.generation += 1
    }

    func record(id: String, token: UUID, generation: Int, frame: CGRect) {
        guard generation == Self.generation else { return }
        frames[id, default: [:]][token] = frame
    }

    /// Every frame, by identifier, then in reading order.
    func snapshot() -> [(String, CGRect)] {
        var out: [(String, CGRect)] = []
        for id in frames.keys.sorted() {
            let rects = (frames[id] ?? [:]).values.sorted { a, b in
                (a.minY, a.minX) < (b.minY, b.minX)
            }
            for r in rects {
                out.append((id, r))
            }
        }
        return out
    }
}
