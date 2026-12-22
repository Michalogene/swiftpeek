// SwiftPeek differential conformance harness: measures the device, the system bars (with
// their views and screenshots, Glass.swift), a gallery of controls, the text styles at every
// Dynamic Type size, the SF Symbols SwiftPeek maps and every fixture preview (landscape ones
// turned), then the device and the bars in landscape, writes `Documents/conformance.json`
// (`swiftpeek-conformance/1`, parsed by crates/conformance/src/reference.rs), then exits.

import SwiftUI
import UIKit

@MainActor
final class ConformanceRunner {
    private let window: UIWindow
    /// Time given to SwiftUI to lay a screen out and run its appear actions.
    private let settle: TimeInterval = 0.6
    private var chrome: [String: Any] = [:]
    private var landscape: [String: Any] = [:]
    private var results: [[String: Any]] = []
    private var gallery: [String: Any] = [:]
    private var galleryViews: [String: Any] = [:]
    /// The orientation last requested (the window starts in portrait).
    private var isLandscape = false

    init(window: UIWindow) {
        self.window = window
    }

    func start() {
        UIView.setAnimationsEnabled(false)
        log("measuring \(ConformanceFixtures.all.count) previews")
        measureChrome { [self] bars in
            chrome = bars
            measureGalleries { [self] in
                next(0)
            }
        }
    }

    // MARK: - Orientation

    /// Turns the window scene to landscape (top of the device on the left, UIKit's
    /// `landscapeRight`) or back to portrait, then waits for the rotation to settle.
    private func orient(landscape: Bool, then done: @escaping () -> Void) {
        guard landscape != isLandscape, let scene = window.windowScene else {
            done()
            return
        }
        isLandscape = landscape
        let mask: UIInterfaceOrientationMask = landscape ? .landscapeRight : .portrait
        scene.requestGeometryUpdate(.iOS(interfaceOrientations: mask)) { error in
            print("[swiftpeek-conformance] rotation failed: \(error)")
        }
        after(1.0) {
            done()
        }
    }

    /// The device and the bars in landscape.
    private func measureLandscape(then done: @escaping () -> Void) {
        window.rootViewController = UIViewController()
        orient(landscape: true) { [self] in
            measureChrome(prefix: "landscape") { [self] bars in
                let screen = window.screen
                let insets = window.safeAreaInsets
                let statusBar = window.windowScene?.statusBarManager?.statusBarFrame ?? .zero
                landscape = [
                    "screen": [
                        "width": Double(window.bounds.width),
                        "height": Double(window.bounds.height),
                        "scale": Double(screen.scale),
                    ],
                    "safeArea": [
                        "top": Double(insets.top),
                        "left": Double(insets.left),
                        "bottom": Double(insets.bottom),
                        "right": Double(insets.right),
                    ],
                    "statusBar": rect(statusBar),
                    "chrome": bars,
                ]
                orient(landscape: false, then: done)
            }
        }
    }

    // MARK: - System bars

    /// The frames of an inline and a large navigation bar, a toolbar and a tab bar, as UIKit
    /// lays them out on this device (SwiftUI's bars are these UIKit bars), with the views
    /// under each bar (`views`) and a screenshot of each screen (`<prefix>-*.png`).
    private func measureChrome(
        prefix: String = "portrait", then done: @escaping ([String: Any]) -> Void
    ) {
        var bars: [String: Any] = [:]
        var views: [String: Any] = [:]
        let inline = UIViewController()
        inline.title = "Inline"
        inline.navigationItem.largeTitleDisplayMode = .never
        inline.navigationItem.rightBarButtonItem = UIBarButtonItem(systemItem: .add)
        inline.toolbarItems = [UIBarButtonItem(systemItem: .done)]
        let nav = UINavigationController(rootViewController: inline)
        nav.setToolbarHidden(false, animated: false)
        window.rootViewController = nav
        after(settle) { [self] in
            bars["navigationBar"] = rect(inWindow: nav.navigationBar)
            bars["toolbar"] = rect(inWindow: nav.toolbar)
            views["navigationBar"] = ChromeViews.dump(nav.navigationBar)
            views["toolbar"] = ChromeViews.dump(nav.toolbar)
            Screenshot.request("\(prefix)-inline") { [self] in
                let large = UIViewController()
                large.title = "Large"
                let largeNav = UINavigationController(rootViewController: large)
                largeNav.navigationBar.prefersLargeTitles = true
                window.rootViewController = largeNav
                after(settle) { [self] in
                    bars["navigationBarLarge"] = rect(inWindow: largeNav.navigationBar)
                    views["navigationBarLarge"] = ChromeViews.dump(largeNav.navigationBar)
                    Screenshot.request("\(prefix)-large") { [self] in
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
                            bars["tabBar"] = rect(inWindow: tabs.tabBar)
                            views["tabBar"] = ChromeViews.dump(tabs.tabBar)
                            bars["views"] = views
                            Screenshot.request("\(prefix)-tabs") {
                                done(bars)
                            }
                        }
                    }
                }
            }
        }
    }

    // MARK: - Galleries

    /// SwiftUI controls and the navigation chrome in light and dark: frames (light) and
    /// screenshots of both.
    private func measureGalleries(then done: @escaping () -> Void) {
        let screens: [(String, Bool, @MainActor () -> AnyView)] = [
            ("controls-light", false, { AnyView(ControlGallery()) }),
            ("controls-dark", true, { AnyView(ControlGallery()) }),
            ("navigation-light", false, { AnyView(NavigationGallery()) }),
            ("navigation-dark", true, { AnyView(NavigationGallery()) }),
        ]
        func step(_ i: Int) {
            guard i < screens.count else {
                window.overrideUserInterfaceStyle = .light
                done()
                return
            }
            let (name, dark, make) = screens[i]
            FrameRecorder.shared.reset()
            window.overrideUserInterfaceStyle = dark ? .dark : .light
            let host = UIHostingController(rootView: make())
            window.rootViewController = host
            after(settle + 0.4) { [self] in
                if !dark {
                    gallery[name] = FrameRecorder.shared.snapshot().map { id, frame in
                        ["id": id, "frame": rect(frame)] as [String: Any]
                    }
                    galleryViews[name] = ChromeViews.dump(host.view, maxDepth: 12, limit: 400)
                }
                Screenshot.request(name) {
                    step(i + 1)
                }
            }
        }
        step(0)
    }

    // MARK: - Fixtures

    private func next(_ i: Int) {
        let all = ConformanceFixtures.all
        guard i < all.count else {
            measureLandscape { [self] in
                finish()
            }
            return
        }
        let fixture = all[i]
        // Nothing of the previous fixture may stay on screen (a presented sheet).
        window.rootViewController?.dismiss(animated: false)
        orient(landscape: fixture.landscape) { [self] in
            show(fixture, then: { [self] in next(i + 1) })
        }
    }

    /// Shows one fixture preview and records its probe frames.
    private func show(_ fixture: ConformanceFixture, then done: @escaping () -> Void) {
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
                logScrollViews(in: window)
                done()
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

    /// `UIFont.preferredFont(forTextStyle:compatibleWith:)` at every size category, named
    /// like SwiftUI's `DynamicTypeSize` (`large` is the default).
    private func fonts() -> [[String: Any]] {
        let styles: [(String, UIFont.TextStyle)] = [
            ("largeTitle", .largeTitle), ("title", .title1), ("title2", .title2),
            ("title3", .title3), ("headline", .headline), ("body", .body),
            ("callout", .callout), ("subheadline", .subheadline), ("footnote", .footnote),
            ("caption", .caption1), ("caption2", .caption2),
        ]
        let categories: [(String, UIContentSizeCategory)] = [
            ("xSmall", .extraSmall), ("small", .small), ("medium", .medium), ("large", .large),
            ("xLarge", .extraLarge), ("xxLarge", .extraExtraLarge),
            ("xxxLarge", .extraExtraExtraLarge), ("accessibility1", .accessibilityMedium),
            ("accessibility2", .accessibilityLarge), ("accessibility3", .accessibilityExtraLarge),
            ("accessibility4", .accessibilityExtraExtraLarge),
            ("accessibility5", .accessibilityExtraExtraExtraLarge),
        ]
        var out: [[String: Any]] = []
        for (category, size) in categories {
            let traits = UITraitCollection(preferredContentSizeCategory: size)
            for (name, style) in styles {
                let font = UIFont.preferredFont(forTextStyle: style, compatibleWith: traits)
                out.append([
                    "style": name,
                    "category": category,
                    "pointSize": Double(font.pointSize),
                    "lineHeight": Double(font.lineHeight),
                    "ascender": Double(font.ascender),
                    "descender": Double(font.descender),
                    "leading": Double(font.leading),
                ])
            }
        }
        return out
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
            "landscape": landscape,
            "gallery": gallery,
            "galleryViews": galleryViews,
            "fonts": fonts(),
            "symbols": SymbolMetrics.measure(),
            "fixtures": results,
        ]
        // JSON has no NaN or infinity, and `JSONSerialization` raises an Objective-C
        // exception on them, which Swift cannot catch: the app then dies before writing
        // anything (the iOS 26.2 run of Stage 13c timed out on every device after its last
        // screenshot). Non-finite numbers become `null`.
        let clean = Self.sanitized(document)
        guard JSONSerialization.isValidJSONObject(clean) else {
            log("the results are not a valid JSON object")
            exit(1)
        }
        do {
            let data = try JSONSerialization.data(
                withJSONObject: clean, options: [.prettyPrinted, .sortedKeys])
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

    /// `value` with every non-finite number replaced by `NSNull`.
    private static func sanitized(_ value: Any) -> Any {
        switch value {
        case let b as Bool: return b
        case let i as Int: return i
        case let d as Double: return d.isFinite ? d : NSNull()
        case let f as CGFloat: return f.isFinite ? Double(f) : NSNull()
        case let f as Float: return f.isFinite ? Double(f) : NSNull()
        case let list as [Any]: return list.map(sanitized)
        case let map as [String: Any]: return map.mapValues(sanitized)
        default: return value
        }
    }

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

    /// Where UIKit says the scroll views are: tells a scroll that did not happen from a
    /// probe that did not see it.
    private func logScrollViews(in root: UIView) {
        var pending = [root]
        while let view = pending.popLast() {
            pending.append(contentsOf: view.subviews)
            if let scroll = view as? UIScrollView {
                log(
                    "  scroll \(rect(inWindow: scroll)) offset \(scroll.contentOffset)"
                        + " content \(scroll.contentSize) inset \(scroll.adjustedContentInset)")
            }
        }
    }

    private func log(_ message: String) {
        print("[swiftpeek-conformance] \(message)")
    }
}
