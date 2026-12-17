// SwiftPeek differential conformance harness: what the system chrome looks like (Stage 13b).
// The bars and controls of iOS 26 (Liquid Glass) are drawn by UIKit views SwiftPeek cannot
// read from a frame alone, so the harness also records:
// - the view tree under each bar (class name, frame, corner radius, alpha, background), as
//   numbers in `conformance.json` (`chrome.views`);
// - the frames of a gallery of SwiftUI controls (`gallery`);
// - simulator screenshots of those screens, taken by `cargo xtask conformance run` through a
//   file handshake. Screenshots are CI artifacts for maintainers only: they contain Apple's
//   fonts and symbols and are never committed (CLAUDE.md, golden rule 5).

import SwiftUI
import UIKit

@MainActor
enum ChromeViews {
    /// The views under `root` (itself included), depth first, with their frames in window
    /// coordinates. Hidden views and their subtrees are skipped.
    static func dump(_ root: UIView, maxDepth: Int = 7, limit: Int = 240) -> [[String: Any]] {
        var out: [[String: Any]] = []
        func visit(_ view: UIView, depth: Int) {
            if out.count >= limit || view.isHidden || view.alpha < 0.01 { return }
            let frame = view.convert(view.bounds, to: nil)
            var entry: [String: Any] = [
                "class": String(describing: type(of: view)),
                "depth": depth,
                "frame": [
                    Double(frame.minX), Double(frame.minY), Double(frame.width),
                    Double(frame.height),
                ],
                "alpha": Double(view.alpha),
                "cornerRadius": Double(view.layer.cornerRadius),
            ]
            if let color = view.backgroundColor {
                entry["background"] = rgba(color, in: view.traitCollection)
            }
            if let label = view as? UILabel {
                entry["text"] = label.text ?? ""
                entry["fontSize"] = Double(label.font.pointSize)
                entry["textColor"] = rgba(label.textColor, in: view.traitCollection)
            }
            if let image = view as? UIImageView {
                entry["tint"] = rgba(image.tintColor, in: view.traitCollection)
            }
            out.append(entry)
            if depth < maxDepth {
                for sub in view.subviews {
                    visit(sub, depth: depth + 1)
                }
            }
        }
        visit(root, depth: 0)
        return out
    }

    /// `[r, g, b, a]` in sRGB, resolved for the view's traits (light / dark).
    static func rgba(_ color: UIColor, in traits: UITraitCollection) -> [Double] {
        var r: CGFloat = 0
        var g: CGFloat = 0
        var b: CGFloat = 0
        var a: CGFloat = 0
        color.resolvedColor(with: traits).getRed(&r, green: &g, blue: &b, alpha: &a)
        return [Double(r), Double(g), Double(b), Double(a)]
    }
}

/// Screenshots by the host: the app writes `Documents/shot-<name>.request`; `cargo xtask
/// conformance run` takes the simulator screenshot and writes `shot-<name>.taken`.
///
/// A run driven by the host (`SWIFTPEEK_DEVICE` set) waits up to two minutes for the answer:
/// `simctl io screenshot` takes seconds on CI runners, and an app that moved on early had its
/// screenshots show the next screen (run 49892977594). A manual run goes on after 8 s. On a
/// timeout the request is withdrawn before the screen changes, and the host discards an image
/// whose request is gone, so a late screenshot never shows the wrong screen.
@MainActor
enum Screenshot {
    private static var documents: URL? {
        try? FileManager.default.url(
            for: .documentDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    }

    private static var hosted: Bool {
        ProcessInfo.processInfo.environment["SWIFTPEEK_DEVICE"] != nil
    }

    static func request(_ name: String, then done: @escaping () -> Void) {
        guard let dir = documents else {
            done()
            return
        }
        let taken = dir.appendingPathComponent("shot-\(name).taken")
        let request = dir.appendingPathComponent("shot-\(name).request")
        try? FileManager.default.removeItem(at: taken)
        // Everything on screen is committed before the host is asked.
        for scene in UIApplication.shared.connectedScenes {
            for window in (scene as? UIWindowScene)?.windows ?? [] {
                window.layoutIfNeeded()
            }
        }
        CATransaction.flush()
        try? Data(name.utf8).write(to: request, options: .atomic)
        // Polls every 0.2 s: 600 polls = 120 s hosted, 40 polls = 8 s manual.
        poll(taken, request: request, name: name, remaining: hosted ? 600 : 40, then: done)
    }

    private static func poll(
        _ taken: URL, request: URL, name: String, remaining: Int,
        then done: @escaping () -> Void
    ) {
        if FileManager.default.fileExists(atPath: taken.path) {
            done()
            return
        }
        if remaining == 0 {
            // Withdraw the request before the screen changes: a late screenshot is discarded.
            try? FileManager.default.removeItem(at: request)
            print("[swiftpeek-conformance] screenshot \(name) timed out; request withdrawn")
            done()
            return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
            MainActor.assumeIsolated {
                poll(taken, request: request, name: name, remaining: remaining - 1, then: done)
            }
        }
    }
}

/// SwiftUI controls in their default and bordered styles, each identified so the probes
/// record their frames.
struct ControlGallery: View {
    @State private var on = true
    @State private var value = 0.4
    @State private var count = 3
    @State private var segment = 0
    @State private var text = "Text"

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Button("Plain") {}.conformanceIdentifier("g.plain")
                Button("Bordered") {}.buttonStyle(.bordered).conformanceIdentifier("g.bordered")
                Button("Prominent") {}.buttonStyle(.borderedProminent)
                    .conformanceIdentifier("g.prominent")
            }
            HStack(spacing: 8) {
                glassButtons
            }
            HStack(spacing: 8) {
                Button("Small") {}.buttonStyle(.bordered).controlSize(.small)
                    .conformanceIdentifier("g.small")
                Button("Large") {}.buttonStyle(.borderedProminent).controlSize(.large)
                    .conformanceIdentifier("g.large")
                Button("Capsule") {}.buttonStyle(.bordered).buttonBorderShape(.capsule)
                    .conformanceIdentifier("g.capsule")
            }
            Toggle("Toggle", isOn: $on).conformanceIdentifier("g.toggle")
            Slider(value: $value).conformanceIdentifier("g.slider")
            Stepper("Stepper \(count)", value: $count).conformanceIdentifier("g.stepper")
            Picker("Segments", selection: $segment) {
                Text("One").tag(0)
                Text("Two").tag(1)
                Text("Three").tag(2)
            }
            .pickerStyle(.segmented)
            .conformanceIdentifier("g.segmented")
            TextField("Field", text: $text).textFieldStyle(.roundedBorder)
                .conformanceIdentifier("g.field")
            ProgressView(value: 0.6).conformanceIdentifier("g.progress")
            Menu("Menu") {
                Button("Item") {}
            }
            .conformanceIdentifier("g.menu")
        }
        .padding()
    }

    /// The iOS 26 glass styles: the iOS 26 SDK ships with Swift 6.2, older SDKs (Xcode 16)
    /// do not have them at all.
    @ViewBuilder private var glassButtons: some View {
        #if compiler(>=6.2)
            if #available(iOS 26.0, *) {
                Button("Glass") {}.buttonStyle(.glass).conformanceIdentifier("g.glass")
                Button("Glass prominent") {}.buttonStyle(.glassProminent)
                    .conformanceIdentifier("g.glassProminent")
                Text("Effect").padding().glassEffect().conformanceIdentifier("g.glassEffect")
            } else {
                Text("No glass").conformanceIdentifier("g.noGlass")
            }
        #else
            Text("No glass").conformanceIdentifier("g.noGlass")
        #endif
    }
}

/// A tab view whose first tab is a navigation stack with a large title, a search field, an
/// inset grouped list and toolbar items: the iOS 26 chrome in one screen.
struct NavigationGallery: View {
    @State private var query = ""

    var body: some View {
        TabView {
            NavigationStack {
                List {
                    Section("Section") {
                        Text("Row one").conformanceIdentifier("n.row1")
                        Text("Row two")
                        Toggle("Switch", isOn: .constant(true))
                    }
                    Section {
                        Label("Label", systemImage: "star")
                        NavigationLink("Link") { Text("Detail") }
                    }
                }
                .listStyle(.insetGrouped)
                .navigationTitle("Title")
                .searchable(text: $query)
                .toolbar {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button("Edit") {}.conformanceIdentifier("n.edit")
                    }
                    ToolbarItem(placement: .topBarLeading) {
                        Button {
                        } label: {
                            Image(systemName: "plus")
                        }
                        .conformanceIdentifier("n.plus")
                    }
                    ToolbarItem(placement: .bottomBar) {
                        Button("Bottom") {}.conformanceIdentifier("n.bottom")
                    }
                }
            }
            .tabItem { Label("Home", systemImage: "house") }
            Text("Second")
                .tabItem { Label("Settings", systemImage: "gearshape") }
            Text("Third")
                .tabItem { Label("Profile", systemImage: "person") }
        }
    }
}
