// SwiftPeek differential conformance harness: measures the device, the system bars, the
// text styles, the SF Symbols SwiftPeek maps and every fixture preview, writes `Documents/conformance.json`
// (`swiftpeek-conformance/1`, parsed by crates/conformance/src/reference.rs), then exits.

import SwiftUI
import UIKit

@MainActor
final class ConformanceRunner {
    private let window: UIWindow
    /// Time given to SwiftUI to lay a screen out and run its appear actions.
    private let settle: TimeInterval = 0.6
    private var chrome: [String: Any] = [:]
    private var results: [[String: Any]] = []

    init(window: UIWindow) {
        self.window = window
    }

    func start() {
        UIView.setAnimationsEnabled(false)
        log("measuring \(ConformanceFixtures.all.count) previews")
        measureChrome { [self] in
            next(0)
        }
    }

    // MARK: - System bars

    /// The frames of an inline and a large navigation bar, a toolbar and a tab bar, as UIKit
    /// lays them out on this device (SwiftUI's bars are these UIKit bars).
    private func measureChrome(then done: @escaping () -> Void) {
        let inline = UIViewController()
        inline.title = "Inline"
        inline.navigationItem.largeTitleDisplayMode = .never
        inline.toolbarItems = [UIBarButtonItem(systemItem: .done)]
        let nav = UINavigationController(rootViewController: inline)
        nav.setToolbarHidden(false, animated: false)
        window.rootViewController = nav
        after(settle) { [self] in
            chrome["navigationBar"] = rect(inWindow: nav.navigationBar)
            chrome["toolbar"] = rect(inWindow: nav.toolbar)
            let large = UIViewController()
            large.title = "Large"
            let largeNav = UINavigationController(rootViewController: large)
            largeNav.navigationBar.prefersLargeTitles = true
            window.rootViewController = largeNav
            after(settle) { [self] in
                chrome["navigationBarLarge"] = rect(inWindow: largeNav.navigationBar)
                let tabs = UITabBarController()
                let first = UIViewController()
                first.tabBarItem = UITabBarItem(
                    title: "First", image: UIImage(systemName: "house"), tag: 0)
                let second = UIViewController()
                second.tabBarItem = UITabBarItem(
                    title: "Second", image: UIImage(systemName: "gearshape"), tag: 1)
                tabs.viewControllers = [first, second]
                window.rootViewController = tabs
                after(settle) { [self] in
                    chrome["tabBar"] = rect(inWindow: tabs.tabBar)
                    done()
                }
            }
        }
    }

    // MARK: - Fixtures

    private func next(_ i: Int) {
        let all = ConformanceFixtures.all
        guard i < all.count else {
            finish()
            return
        }
        let fixture = all[i]
        // Nothing of the previous fixture may stay on screen (a presented sheet).
        window.rootViewController?.dismiss(animated: false)
        FrameRecorder.shared.reset()
        window.overrideUserInterfaceStyle = fixture.dark ? .dark : .light
        let host = UIHostingController(rootView: fixture.make())
        window.rootViewController = host
        after(settle) { [self] in
            host.view.setNeedsLayout()
            host.view.layoutIfNeeded()
            // A presentation (sheet) runs its transition even with animations off.
            let extra = host.presentedViewController == nil ? 0.25 : 1.5
            after(extra) { [self] in
                let probes = FrameRecorder.shared.snapshot()
                let ax = Dictionary(grouping: accessibilityFrames(in: window), by: { $0.0 })
                let probeCounts = Dictionary(grouping: probes, by: { $0.0 }).mapValues(\.count)
                var frames: [[String: Any]] = []
                for (id, frame) in probes {
                    var entry: [String: Any] = ["id": id, "frame": rect(frame)]
                    // The accessibility frame, when both sides are unambiguous.
                    if probeCounts[id] == 1, let elements = ax[id], elements.count == 1,
                        let element = elements.first
                    {
                        entry["ax"] = rect(element.1)
                    }
                    frames.append(entry)
                }
                results.append([
                    "file": fixture.file,
                    "preview": fixture.preview,
                    "label": fixture.label,
                    "status": "ok",
                    "frames": frames,
                ])
                log("\(fixture.file) #\(fixture.preview): \(frames.count) frames")
                next(i + 1)
            }
        }
    }

    /// Accessibility elements that have an identifier, with their frames in screen
    /// coordinates (window coordinates on an unrotated iPhone).
    private func accessibilityFrames(in root: UIView) -> [(String, CGRect)] {
        var out: [(String, CGRect)] = []
        var visited = 0
        func visit(_ element: NSObject, depth: Int) {
            visited += 1
            if depth > 80 || visited > 20_000 { return }
            if let identified = element as? UIAccessibilityIdentification,
                let id = identified.accessibilityIdentifier, !id.isEmpty
            {
                out.append((id, element.accessibilityFrame))
            }
            if let elements = element.accessibilityElements {
                for case let child as NSObject in elements {
                    visit(child, depth: depth + 1)
                }
            } else {
                let count = element.accessibilityElementCount()
                if count != NSNotFound && count > 0 {
                    for k in 0..<count {
                        if let child = element.accessibilityElement(at: k) as? NSObject {
                            visit(child, depth: depth + 1)
                        }
                    }
                }
            }
            if let view = element as? UIView {
                for sub in view.subviews {
                    visit(sub, depth: depth + 1)
                }
            }
        }
        visit(root, depth: 0)
        return out
    }

    // MARK: - Device and output

    /// `UIFont.preferredFont(forTextStyle:)` at the default size category (Large).
    private func fonts() -> [[String: Any]] {
        let styles: [(String, UIFont.TextStyle)] = [
            ("largeTitle", .largeTitle), ("title", .title1), ("title2", .title2),
            ("title3", .title3), ("headline", .headline), ("body", .body),
            ("callout", .callout), ("subheadline", .subheadline), ("footnote", .footnote),
            ("caption", .caption1), ("caption2", .caption2),
        ]
        let traits = UITraitCollection(preferredContentSizeCategory: .large)
        return styles.map { name, style in
            let font = UIFont.preferredFont(forTextStyle: style, compatibleWith: traits)
            return [
                "style": name,
                "pointSize": Double(font.pointSize),
                "lineHeight": Double(font.lineHeight),
                "ascender": Double(font.ascender),
                "descender": Double(font.descender),
                "leading": Double(font.leading),
            ]
        }
    }

    private func finish() {
        let env = ProcessInfo.processInfo.environment
        let screen = window.screen
        var corner: Any = NSNull()
        // Private and undocumented: read only when the screen answers it.
        if screen.responds(to: NSSelectorFromString("_displayCornerRadius")),
            let value = screen.value(forKey: "_displayCornerRadius") as? NSNumber
        {
            corner = value.doubleValue
        }
        let insets = window.safeAreaInsets
        let statusBar = window.windowScene?.statusBarManager?.statusBarFrame ?? .zero
        let document: [String: Any] = [
            "format": "swiftpeek-conformance/1",
            "device": env["SWIFTPEEK_DEVICE"] ?? "unknown",
            "system": [
                "name": UIDevice.current.systemName,
                "version": UIDevice.current.systemVersion,
                "model": env["SIMULATOR_DEVICE_NAME"] ?? UIDevice.current.model,
                "modelIdentifier": env["SIMULATOR_MODEL_IDENTIFIER"] ?? "",
                "xcode": env["SWIFTPEEK_XCODE"] ?? "",
            ],
            "screen": [
                "width": Double(screen.bounds.width),
                "height": Double(screen.bounds.height),
                "scale": Double(screen.scale),
                "cornerRadius": corner,
            ],
            "safeArea": [
                "top": Double(insets.top),
                "left": Double(insets.left),
                "bottom": Double(insets.bottom),
                "right": Double(insets.right),
            ],
            "statusBar": rect(statusBar),
            "chrome": chrome,
            "fonts": fonts(),
            "symbols": SymbolMetrics.measure(),
            "fixtures": results,
        ]
        do {
            let data = try JSONSerialization.data(
                withJSONObject: document, options: [.prettyPrinted, .sortedKeys])
            let dir = try FileManager.default.url(
                for: .documentDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            try data.write(to: dir.appendingPathComponent("conformance.json"), options: .atomic)
            try Data("done\n".utf8).write(
                to: dir.appendingPathComponent("conformance.done"), options: .atomic)
            log("wrote \(dir.appendingPathComponent("conformance.json").path)")
            exit(0)
        } catch {
            log("failed to write the results: \(error)")
            exit(1)
        }
    }

    // MARK: - Helpers

    private func after(_ delay: TimeInterval, _ body: @escaping @MainActor () -> Void) {
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
            MainActor.assumeIsolated { body() }
        }
    }

    private func rect(inWindow view: UIView) -> [Double] {
        rect(view.convert(view.bounds, to: nil))
    }

    private func rect(_ r: CGRect) -> [Double] {
        [Double(r.minX), Double(r.minY), Double(r.width), Double(r.height)]
    }

    private func log(_ message: String) {
        print("[swiftpeek-conformance] \(message)")
    }
}
