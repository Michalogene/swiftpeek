// SF Symbol metrics (Stage 12b): numbers only, measured on the simulator and written into the
// reference so SwiftPeek can size `Image(systemName:)` like SwiftUI. No symbol artwork is
// read or copied: only sizes, insets and baselines.

import SwiftUI
import UIKit

@MainActor
enum SymbolMetrics {
    /// The point size every symbol is measured at (sizes scale linearly with it).
    static let pointSize: CGFloat = 100

    /// Symbols measured in every weight and scale (the ratios apply to the others).
    static let variantNames = [
        "star", "heart", "xmark", "checkmark.seal.fill", "gearshape", "person.crop.circle",
        "chevron.right", "plus", "bell.fill", "magnifyingglass",
    ]

    static let weights: [(String, UIImage.SymbolWeight, Font.Weight)] = [
        ("ultraLight", .ultraLight, .ultraLight), ("regular", .regular, .regular),
        ("semibold", .semibold, .semibold), ("bold", .bold, .bold), ("black", .black, .black),
    ]

    static let scales: [(String, UIImage.SymbolScale, Image.Scale)] = [
        ("small", .small, .small), ("medium", .medium, .medium), ("large", .large, .large),
    ]

    /// `[name, uiWidth, uiHeight, insetTop, insetLeft, insetBottom, insetRight, baseline,
    /// swiftUIWidth, swiftUIHeight]` at the regular weight and medium scale, `null` sizes for
    /// names the system does not know.
    static func measure() -> [String: Any] {
        var entries: [[Any]] = []
        for name in ConformanceSymbols.names {
            entries.append(entry(name, weight: weights[1], scale: scales[1]))
        }
        var variants: [[Any]] = []
        for name in variantNames {
            for w in weights {
                for s in scales {
                    var e = entry(name, weight: w, scale: s)
                    e.insert(s.0, at: 1)
                    e.insert(w.0, at: 1)
                    variants.append(e)
                }
            }
        }
        return [
            "pointSize": Double(pointSize),
            "columns": [
                "name", "uiWidth", "uiHeight", "insetTop", "insetLeft", "insetBottom",
                "insetRight", "baseline", "width", "height",
            ],
            "entries": entries,
            "variants": variants,
        ]
    }

    private static func entry(
        _ name: String,
        weight: (String, UIImage.SymbolWeight, Font.Weight),
        scale: (String, UIImage.SymbolScale, Image.Scale)
    ) -> [Any] {
        let config = UIImage.SymbolConfiguration(
            pointSize: pointSize, weight: weight.1, scale: scale.1)
        guard let image = UIImage(systemName: name, withConfiguration: config) else {
            return [name, NSNull(), NSNull(), NSNull(), NSNull(), NSNull(), NSNull(), NSNull(),
                    NSNull(), NSNull()]
        }
        let insets = image.alignmentRectInsets
        let host = UIHostingController(
            rootView: Image(systemName: name)
                .font(.system(size: pointSize, weight: weight.2))
                .imageScale(scale.2)
                .fixedSize()
        )
        let fitted = host.sizeThatFits(in: CGSize(width: 10_000, height: 10_000))
        func r(_ v: CGFloat) -> Double { (Double(v) * 1000).rounded() / 1000 }
        return [
            name, r(image.size.width), r(image.size.height), r(insets.top), r(insets.left),
            r(insets.bottom), r(insets.right), r(image.baselineOffsetFromBottom ?? 0),
            r(fitted.width), r(fitted.height),
        ]
    }
}
