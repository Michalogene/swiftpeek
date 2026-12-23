// SwiftPeek interpreter prelude: what `Canvas` draws with (ADR-0032), the contexts of
// `TimelineView`, `ModifiedContent` and the reduction of preferences.
//
// A `GraphicsContext` is a value: its state (opacity, transform, filters, clips) is copied, its
// drawing goes to a shared log that `crates/runtime/src/canvas.rs` turns into commands.

class _DrawingLog {
    /// Each operation: name, state, arguments.
    var ops: [[Any]] = []
}

struct GraphicsContext {
    var opacity: Double = 1
    var blendMode: BlendMode = .normal
    var transform: CGAffineTransform = CGAffineTransform.identity
    var environment: EnvironmentValues = EnvironmentValues()
    var clipBoundingRect: CGRect = .zero
    var _filters: [GraphicsContext.Filter] = []
    /// Each clip: log of the mask, transform, opacity, inverse.
    var _clips: [[Any]] = []
    var _symbols: [Any] = []
    var _log: _DrawingLog = _DrawingLog()

    struct Filter {
        var _name: String
        var _args: [Any] = []

        static func blur(radius: CGFloat, options: Any? = nil) -> Filter { Filter(_name: "blur", _args: [radius]) }
        static func shadow(
            color: Color = Color(white: 0, opacity: 0.33), radius: CGFloat, x: CGFloat = 0, y: CGFloat = 0,
            blendMode: BlendMode = .normal, options: GraphicsContext.ShadowOptions = []
        ) -> Filter {
            Filter(_name: "shadow", _args: [color, radius, x, y, options.contains(.shadowOnly)])
        }
        static func colorMultiply(_ color: Color) -> Filter { Filter(_name: "colorMultiply", _args: [color]) }
        static func hueRotation(_ angle: Angle) -> Filter { Filter(_name: "hueRotation", _args: [angle]) }
        static func saturation(_ amount: Double) -> Filter { Filter(_name: "saturation", _args: [amount]) }
        static func brightness(_ amount: Double) -> Filter { Filter(_name: "brightness", _args: [amount]) }
        static func contrast(_ amount: Double) -> Filter { Filter(_name: "contrast", _args: [amount]) }
        static func grayscale(_ amount: Double) -> Filter { Filter(_name: "grayscale", _args: [amount]) }
        static func colorInvert(_ amount: Double = 1) -> Filter { Filter(_name: "colorInvert") }
        static var luminanceToAlpha: Filter { Filter(_name: "luminanceToAlpha") }
        static func projectionTransform(_ matrix: Any) -> Filter { Filter(_name: "transform", _args: [matrix]) }
        static func alphaThreshold(min: Double, max: Double = 1, color: Color = Color.black) -> Filter {
            Filter(_name: "alphaThreshold", _args: [min, max, color])
        }
    }

    struct ShadowOptions: OptionSet {
        var rawValue: Int
        init(rawValue: Int) { self.rawValue = rawValue }
        static let shadowAbove = ShadowOptions(rawValue: 1)
        static let shadowOnly = ShadowOptions(rawValue: 2)
        static let invertsAlpha = ShadowOptions(rawValue: 4)
        static let disablesGroup = ShadowOptions(rawValue: 8)
    }

    struct ClipOptions: OptionSet {
        var rawValue: Int
        init(rawValue: Int) { self.rawValue = rawValue }
        static let inverse = ClipOptions(rawValue: 1)
    }

    struct GradientOptions: OptionSet {
        var rawValue: Int
        init(rawValue: Int) { self.rawValue = rawValue }
        static let `repeat` = GradientOptions(rawValue: 1)
        static let mirror = GradientOptions(rawValue: 2)
        static let linearColor = GradientOptions(rawValue: 4)
    }

    struct Shading {
        var _name: String
        var _args: [Any] = []

        static func color(_ color: Color) -> Shading { Shading(_name: "style", _args: [color]) }
        static func color(
            _ space: Color.RGBColorSpace = .sRGB, red: Double, green: Double, blue: Double, opacity: Double = 1
        ) -> Shading {
            Shading(_name: "style", _args: [Color(red: red, green: green, blue: blue, opacity: opacity)])
        }
        static func color(_ space: Color.RGBColorSpace = .sRGB, white: Double, opacity: Double = 1) -> Shading {
            Shading(_name: "style", _args: [Color(white: white, opacity: opacity)])
        }
        static func style(_ style: Any) -> Shading { Shading(_name: "style", _args: [style]) }
        static func linearGradient(
            _ gradient: Gradient, startPoint: CGPoint, endPoint: CGPoint, options: GradientOptions = []
        ) -> Shading {
            Shading(_name: "linear", _args: [gradient, startPoint, endPoint])
        }
        static func radialGradient(
            _ gradient: Gradient, center: CGPoint, startRadius: CGFloat, endRadius: CGFloat,
            options: GradientOptions = []
        ) -> Shading {
            Shading(_name: "radial", _args: [gradient, center, startRadius, endRadius])
        }
        static func conicGradient(
            _ gradient: Gradient, center: CGPoint, angle: Angle = Angle(degrees: 0), options: GradientOptions = []
        ) -> Shading {
            Shading(_name: "conic", _args: [gradient, center, angle])
        }
        static func tiledImage(
            _ image: Image, origin: CGPoint = .zero, sourceRect: CGRect = .zero, scale: CGFloat = 1
        ) -> Shading {
            Shading(_name: "tiled", _args: [image])
        }
        static func palette(_ array: [Shading]) -> Shading { array.first ?? Shading.foreground }
        static var foreground: Shading { Shading(_name: "foreground") }
        static var backdrop: Shading { Shading(_name: "foreground") }
    }

    /// What `resolve(_:)` and `resolveSymbol(id:)` give.
    struct ResolvedText {
        var shading: Shading = Shading.foreground
        var _view: Any
        func measure(in size: CGSize) -> CGSize { _canvasMeasure(_view, size) }
        func firstBaseline(in size: CGSize) -> CGFloat { _canvasMeasure(_view, size).height * 0.78 }
        func lastBaseline(in size: CGSize) -> CGFloat { _canvasMeasure(_view, size).height * 0.78 }
    }

    struct ResolvedImage {
        var shading: Shading? = nil
        var _view: Any
        var size: CGSize { _canvasMeasure(_view, nil) }
        var baseline: CGFloat { size.height }
    }

    struct ResolvedSymbol {
        var _view: Any
        var size: CGSize { _canvasMeasure(_view, nil) }
    }

    var _state: [Any] { [opacity, blendMode, _filters, _clips, transform] }

    func _add(_ name: String, _ args: [Any]) { _log.ops.append([name, _state, args]) }

    mutating func translateBy(x: CGFloat, y: CGFloat) { transform = transform.translatedBy(x: x, y: y) }
    mutating func scaleBy(x: CGFloat, y: CGFloat) { transform = transform.scaledBy(x: x, y: y) }
    mutating func rotate(by angle: Angle) { transform = transform.rotated(by: angle.radians) }
    mutating func concatenate(_ matrix: CGAffineTransform) { transform = matrix.concatenating(transform) }
    mutating func addFilter(_ filter: Filter, options: Any? = nil) { _filters.append(filter) }

    mutating func clip(to path: Path, style: FillStyle = FillStyle(), options: ClipOptions = []) {
        var mask = GraphicsContext()
        mask.fill(path, with: Shading.color(Color.black), style: style)
        _clips.append([mask._log.ops, transform, 1.0, options.contains(.inverse)])
    }

    mutating func clipToLayer(
        opacity: Double = 1, options: ClipOptions = [], content: (inout GraphicsContext) throws -> Void
    ) rethrows {
        var mask = _layer()
        try content(&mask)
        _clips.append([mask._log.ops, transform, opacity, options.contains(.inverse)])
    }

    func _layer() -> GraphicsContext {
        var layer = GraphicsContext()
        layer.environment = environment
        layer.clipBoundingRect = clipBoundingRect
        layer._symbols = _symbols
        return layer
    }

    func drawLayer(content: (inout GraphicsContext) throws -> Void) rethrows {
        var layer = _layer()
        try content(&layer)
        _add("layer", [layer._log.ops])
    }

    func fill(_ path: Path, with shading: Shading, style: FillStyle = FillStyle()) {
        _add("fill", [path, shading, style])
    }
    func stroke(_ path: Path, with shading: Shading, lineWidth: CGFloat = 1) {
        _add("stroke", [path, shading, StrokeStyle(lineWidth: lineWidth)])
    }
    func stroke(_ path: Path, with shading: Shading, style: StrokeStyle) {
        _add("stroke", [path, shading, style])
    }

    func resolve(_ text: Text) -> ResolvedText { ResolvedText(_view: text) }
    func resolve(_ image: Image) -> ResolvedImage { ResolvedImage(_view: image) }
    func resolve(_ shading: Shading) -> Shading { shading }

    /// `symbols: { … }`: pairs of a tag and a view.
    func resolveSymbol(id: AnyHashable) -> ResolvedSymbol? {
        for symbol in _symbols where symbol[0] == id {
            return ResolvedSymbol(_view: symbol[1])
        }
        return nil
    }

    func draw(_ text: ResolvedText, at point: CGPoint, anchor: UnitPoint = .center) {
        _add("view", [text._view, point, anchor, text.shading])
    }
    func draw(_ text: ResolvedText, in rect: CGRect) { _add("view", [text._view, rect, nil, text.shading]) }
    func draw(_ image: ResolvedImage, at point: CGPoint, anchor: UnitPoint = .center) {
        _add("view", [image._view, point, anchor, image.shading])
    }
    func draw(_ image: ResolvedImage, in rect: CGRect, style: FillStyle = FillStyle()) {
        _add("image", [image._view, rect, nil, image.shading])
    }
    func draw(_ symbol: ResolvedSymbol, at point: CGPoint, anchor: UnitPoint = .center) {
        _add("view", [symbol._view, point, anchor, nil])
    }
    func draw(_ symbol: ResolvedSymbol, in rect: CGRect) { _add("image", [symbol._view, rect, nil, nil]) }
    func draw(_ text: Text, at point: CGPoint, anchor: UnitPoint = .center) {
        _add("view", [text, point, anchor, nil])
    }
    func draw(_ text: Text, in rect: CGRect) { _add("view", [text, rect, nil, nil]) }
    func draw(_ image: Image, at point: CGPoint, anchor: UnitPoint = .center) {
        _add("view", [image, point, anchor, nil])
    }
    func draw(_ image: Image, in rect: CGRect, style: FillStyle = FillStyle()) {
        _add("image", [image, rect, nil, nil])
    }

    /// Core Graphics code draws nothing.
    func withCGContext(content: (Any) throws -> Void) rethrows {}
}

struct TimelineViewDefaultContext {
    var date: Date
    var cadence: Cadence = Cadence.live

    enum Cadence: Comparable {
        case live, seconds, minutes
    }
    func invalidateTimelineContent() {}
}

struct ModifiedContent: View {
    var content: Any
    var modifier: Any
    init(content: Any, modifier: Any) {
        self.content = content
        self.modifier = modifier
    }
    var body: some View { content.modifier(modifier) }
}

protocol PreferenceKey {}

protocol LayoutValueKey {}

/// The value of a `LayoutValueKey` for a subview that does not set it.
func _layoutDefault(_ key: Any) -> Any { key.defaultValue }

extension PreferenceKey {
    static var defaultValue: Any? { nil }
}

/// The value of preference `key` for what the views of a subtree set, in order.
func _reducePreference(_ key: Any, _ values: [Any]) -> Any {
    guard var value = values.first else { return key.defaultValue }
    for next in values.dropFirst() {
        key.reduce(value: &value, nextValue: { next })
    }
    return value
}

extension Alignment {
    var horizontal: HorizontalAlignment {
        switch self {
        case .leading, .topLeading, .bottomLeading, .leadingFirstTextBaseline: return .leading
        case .trailing, .topTrailing, .bottomTrailing: return .trailing
        default: return .center
        }
    }
    var vertical: VerticalAlignment {
        switch self {
        case .top, .topLeading, .topTrailing: return .top
        case .bottom, .bottomLeading, .bottomTrailing: return .bottom
        case .leadingFirstTextBaseline, .centerFirstTextBaseline: return .firstTextBaseline
        default: return .center
        }
    }
}

extension EditMode {
    var isEditing: Bool { self != .inactive }
}
