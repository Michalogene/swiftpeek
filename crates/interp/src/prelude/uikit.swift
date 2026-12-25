// SwiftPeek interpreter prelude: the UIKit and Core Graphics values SwiftUI code mixes in
// (fonts, colors as numbers, Bézier paths, rectangles) and attributed strings. `UIColor` and
// `UIImage` are registry types; what needs the engine goes through `_rgba` and `_imageSize`.

extension Color {
    struct Resolved: Hashable, ShapeStyle {
        var red: Float
        var green: Float
        var blue: Float
        var opacity: Float = 1
        init(red: Float, green: Float, blue: Float, opacity: Float = 1) {
            self.red = red
            self.green = green
            self.blue = blue
            self.opacity = opacity
        }
        init(colorSpace: Any, red: Float, green: Float, blue: Float, opacity: Float = 1) {
            self.init(red: red, green: green, blue: blue, opacity: opacity)
        }
        var linearRed: Float { _linear(red) }
        var linearGreen: Float { _linear(green) }
        var linearBlue: Float { _linear(blue) }
        var cgColor: UIColor { UIColor(red: red, green: green, blue: blue, alpha: opacity) }
    }

    func resolve(in environment: EnvironmentValues) -> Color.Resolved {
        let c = _rgba(self, environment)
        return Color.Resolved(red: c[0], green: c[1], blue: c[2], opacity: c[3])
    }

    var cgColor: UIColor? { UIColor(self) }
}

func _linear(_ c: Float) -> Float {
    c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
}

extension UIColor {
    func getRed(_ red: inout CGFloat, green: inout CGFloat, blue: inout CGFloat, alpha: inout CGFloat) -> Bool {
        let c = _rgba(self, nil)
        red = c[0]
        green = c[1]
        blue = c[2]
        alpha = c[3]
        return true
    }
    func getWhite(_ white: inout CGFloat, alpha: inout CGFloat) -> Bool {
        let c = _rgba(self, nil)
        white = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114
        alpha = c[3]
        return true
    }
    func getHue(
        _ hue: inout CGFloat, saturation: inout CGFloat, brightness: inout CGFloat, alpha: inout CGFloat
    ) -> Bool {
        let c = _rgba(self, nil)
        let top = max(c[0], c[1], c[2]), low = min(c[0], c[1], c[2])
        let span = top - low
        var h: CGFloat = 0
        if span > 0 {
            if top == c[0] {
                h = (c[1] - c[2]) / span
            } else if top == c[1] {
                h = 2 + (c[2] - c[0]) / span
            } else {
                h = 4 + (c[0] - c[1]) / span
            }
        }
        hue = (h < 0 ? h + 6 : h) / 6
        saturation = top > 0 ? span / top : 0
        brightness = top
        alpha = c[3]
        return true
    }
    var components: [CGFloat]? { _rgba(self, nil) }
    var alpha: CGFloat { _rgba(self, nil)[3] }
}

enum UIUserInterfaceStyle: Int { case unspecified, light, dark }
enum UIUserInterfaceIdiom: Int { case unspecified, phone, pad, tv, carPlay, mac, vision }

enum UIUserInterfaceSizeClass: Int { case unspecified, compact, regular }

enum UIContentSizeCategory: Int, Comparable {
    case unspecified, extraSmall, small, medium, large, extraLarge, extraExtraLarge, extraExtraExtraLarge
    case accessibilityMedium, accessibilityLarge, accessibilityExtraLarge, accessibilityExtraExtraLarge
    case accessibilityExtraExtraExtraLarge
    var isAccessibilityCategory: Bool { rawValue >= UIContentSizeCategory.accessibilityMedium.rawValue }
    static func < (lhs: UIContentSizeCategory, rhs: UIContentSizeCategory) -> Bool { lhs.rawValue < rhs.rawValue }
}

struct UITraitCollection {
    var userInterfaceStyle: UIUserInterfaceStyle = UIUserInterfaceStyle.light
    var userInterfaceIdiom: UIUserInterfaceIdiom = UIUserInterfaceIdiom.phone
    var horizontalSizeClass: UIUserInterfaceSizeClass = UIUserInterfaceSizeClass.compact
    var verticalSizeClass: UIUserInterfaceSizeClass = UIUserInterfaceSizeClass.regular
    var preferredContentSizeCategory: UIContentSizeCategory = UIContentSizeCategory.large
    var displayScale: CGFloat = 3
    init() {}
    init(userInterfaceStyle: UIUserInterfaceStyle) { self.userInterfaceStyle = userInterfaceStyle }
    init(preferredContentSizeCategory: UIContentSizeCategory) {
        self.preferredContentSizeCategory = preferredContentSizeCategory
    }
    init(horizontalSizeClass: UIUserInterfaceSizeClass) { self.horizontalSizeClass = horizontalSizeClass }
    init(userInterfaceIdiom: UIUserInterfaceIdiom) { self.userInterfaceIdiom = userInterfaceIdiom }
    init(traitsFrom traits: [UITraitCollection]) {
        for t in traits { self = t }
    }
    static var current: UITraitCollection {
        UITraitCollection(userInterfaceStyle: _isDark() ? UIUserInterfaceStyle.dark : UIUserInterfaceStyle.light)
    }
}

/// The traits a `dynamicProvider` is called with.
func _traits(_ style: String) -> UITraitCollection {
    UITraitCollection(userInterfaceStyle: style == "dark" ? UIUserInterfaceStyle.dark : UIUserInterfaceStyle.light)
}

struct UIFont: Hashable {
    typealias Weight = Font.Weight

    enum TextStyle {
        case largeTitle, title1, title2, title3, headline, subheadline, body, callout, footnote, caption1, caption2
        var _style: Font.TextStyle {
            switch self {
            case .largeTitle: return Font.TextStyle.largeTitle
            case .title1: return Font.TextStyle.title
            case .title2: return Font.TextStyle.title2
            case .title3: return Font.TextStyle.title3
            case .headline: return Font.TextStyle.headline
            case .subheadline: return Font.TextStyle.subheadline
            case .body: return Font.TextStyle.body
            case .callout: return Font.TextStyle.callout
            case .footnote: return Font.TextStyle.footnote
            case .caption1: return Font.TextStyle.caption
            case .caption2: return Font.TextStyle.caption2
            }
        }
        var _size: CGFloat {
            switch self {
            case .largeTitle: return 34
            case .title1: return 28
            case .title2: return 22
            case .title3: return 20
            case .headline, .body: return 17
            case .callout: return 16
            case .subheadline: return 15
            case .footnote: return 13
            case .caption1: return 12
            case .caption2: return 11
            }
        }
    }

    var _font: Font
    var pointSize: CGFloat
    var fontName: String = ".SFUI-Regular"

    init(_font: Font, pointSize: CGFloat, fontName: String = ".SFUI-Regular") {
        self._font = _font
        self.pointSize = pointSize
        self.fontName = fontName
    }
    init?(name: String, size: CGFloat) {
        self.init(_font: Font.custom(name, fixedSize: size), pointSize: size, fontName: name)
    }
    init(descriptor: UIFontDescriptor, size: CGFloat) {
        self = size > 0 ? descriptor._font.withSize(size) : descriptor._font
    }

    static func systemFont(ofSize size: CGFloat, weight: Font.Weight = Font.Weight.regular) -> UIFont {
        UIFont(_font: Font.system(size: size, weight: weight), pointSize: size)
    }
    static func boldSystemFont(ofSize size: CGFloat) -> UIFont {
        systemFont(ofSize: size, weight: Font.Weight.bold)
    }
    static func italicSystemFont(ofSize size: CGFloat) -> UIFont {
        UIFont(_font: Font.system(size: size).italic(), pointSize: size)
    }
    static func monospacedSystemFont(ofSize size: CGFloat, weight: Font.Weight) -> UIFont {
        UIFont(_font: Font.system(size: size, weight: weight, design: Font.Design.monospaced), pointSize: size)
    }
    static func monospacedDigitSystemFont(ofSize size: CGFloat, weight: Font.Weight) -> UIFont {
        UIFont(_font: Font.system(size: size, weight: weight).monospacedDigit(), pointSize: size)
    }
    static func preferredFont(forTextStyle style: UIFont.TextStyle) -> UIFont {
        UIFont(_font: Font.system(style._style), pointSize: style._size)
    }
    static func preferredFont(forTextStyle style: UIFont.TextStyle, compatibleWith traits: Any?) -> UIFont {
        preferredFont(forTextStyle: style)
    }
    static var labelFontSize: CGFloat { 17 }
    static var buttonFontSize: CGFloat { 18 }
    static var systemFontSize: CGFloat { 14 }
    static var smallSystemFontSize: CGFloat { 12 }
    static var familyNames: [String] { Bundle.main._fontFamilies }
    static func fontNames(forFamilyName family: String) -> [String] { Bundle.main._fontNames(family) }

    func withSize(_ size: CGFloat) -> UIFont {
        let font = fontName.hasPrefix(".") ? Font.system(size: size) : Font.custom(fontName, fixedSize: size)
        return UIFont(_font: font, pointSize: size, fontName: fontName)
    }
    var familyName: String { fontName }
    var lineHeight: CGFloat { pointSize * 1.193 }
    var ascender: CGFloat { pointSize * 0.952 }
    var descender: CGFloat { -pointSize * 0.241 }
    var capHeight: CGFloat { pointSize * 0.705 }
    var xHeight: CGFloat { pointSize * 0.526 }
    var leading: CGFloat { 0 }
    var fontDescriptor: UIFontDescriptor { UIFontDescriptor(_font: self) }
}

// Core Text registers fonts by file: those of the project always are.
enum CTFontManagerScope { case none, process, persistent, session, user }
func CTFontManagerRegisterFontsForURL(_ url: Any, _ scope: CTFontManagerScope, _ error: Any?) -> Bool { true }
func CTFontManagerUnregisterFontsForURL(_ url: Any, _ scope: CTFontManagerScope, _ error: Any?) -> Bool { true }
func CTFontManagerRegisterFontURLs(_ urls: Any, _ scope: CTFontManagerScope, _ enabled: Bool, _ handler: Any?) {}
func CTFontManagerRegisterGraphicsFont(_ font: Any, _ error: Any?) -> Bool { true }

struct UIFontDescriptor {
    struct SymbolicTraits: OptionSet {
        var rawValue: Int
        init(rawValue: Int) { self.rawValue = rawValue }
        static let traitItalic = SymbolicTraits(rawValue: 1)
        static let traitBold = SymbolicTraits(rawValue: 2)
        static let traitMonoSpace = SymbolicTraits(rawValue: 1024)
    }
    enum SystemDesign { case `default`, rounded, serif, monospaced }
    enum AttributeName { case traits, family, name, face, size, textStyle, featureSettings, cascadeList, matrix, visibleName }
    enum TraitKey { case weight, width, slant, symbolic }

    var _font: UIFont
    var pointSize: CGFloat { _font.pointSize }
    var symbolicTraits: SymbolicTraits { [] }

    static func preferredFontDescriptor(withTextStyle style: UIFont.TextStyle) -> UIFontDescriptor {
        UIFontDescriptor(_font: UIFont.preferredFont(forTextStyle: style))
    }
    static func preferredFontDescriptor(
        withTextStyle style: UIFont.TextStyle, compatibleWith traits: UITraitCollection?
    ) -> UIFontDescriptor {
        UIFontDescriptor(_font: UIFont.preferredFont(forTextStyle: style))
    }
    init(_font: UIFont) { self._font = _font }
    init(name: String, size: CGFloat) { self._font = UIFont(_font: Font.custom(name, fixedSize: size), pointSize: size, fontName: name) }
    func _with(_ font: Font) -> UIFontDescriptor {
        UIFontDescriptor(_font: UIFont(_font: font, pointSize: _font.pointSize, fontName: _font.fontName))
    }
    func withSymbolicTraits(_ traits: SymbolicTraits) -> UIFontDescriptor? {
        var font = _font._font
        if traits.contains(.traitBold) { font = font.bold() }
        if traits.contains(.traitItalic) { font = font.italic() }
        if traits.contains(.traitMonoSpace) { font = font.monospaced() }
        return _with(font)
    }
    func withDesign(_ design: SystemDesign) -> UIFontDescriptor? { self }
    /// Only the weight of `.traits` and `.size` change the font.
    func addingAttributes(_ attributes: [UIFontDescriptor.AttributeName: Any]) -> UIFontDescriptor {
        var d = self
        if let traits = attributes[UIFontDescriptor.AttributeName.traits] as? [UIFontDescriptor.TraitKey: Any],
           let weight = traits[UIFontDescriptor.TraitKey.weight] as? Font.Weight {
            d = d._with(_font._font.weight(weight))
        }
        if let size = attributes[UIFontDescriptor.AttributeName.size] as? CGFloat {
            d = d.withSize(size)
        }
        return d
    }
    var fontAttributes: [UIFontDescriptor.AttributeName: Any] { [:] }
    func withSize(_ size: CGFloat) -> UIFontDescriptor { UIFontDescriptor(_font: _font.withSize(size)) }
}

class UIFontMetrics {
    static let `default` = UIFontMetrics(forTextStyle: UIFont.TextStyle.body)
    init(forTextStyle style: UIFont.TextStyle) {}
    func scaledFont(for font: UIFont) -> UIFont { font }
    func scaledFont(for font: UIFont, maximumPointSize: CGFloat) -> UIFont { font }
    func scaledValue(for value: CGFloat) -> CGFloat { value }
    func scaledValue(for value: CGFloat, compatibleWith traits: UITraitCollection?) -> CGFloat { value }
    func scaledFont(for font: UIFont, compatibleWith traits: UITraitCollection?) -> UIFont { font }
    func scaledFont(for font: UIFont, maximumPointSize: CGFloat, compatibleWith traits: UITraitCollection?) -> UIFont { font }
}

struct UIRectCorner: OptionSet {
    var rawValue: Int
    init(rawValue: Int) { self.rawValue = rawValue }
    static let topLeft = UIRectCorner(rawValue: 1)
    static let topRight = UIRectCorner(rawValue: 2)
    static let bottomLeft = UIRectCorner(rawValue: 4)
    static let bottomRight = UIRectCorner(rawValue: 8)
    static let allCorners = UIRectCorner(rawValue: 15)
}

/// UIKit's path, drawn as a `Path`.
class UIBezierPath {
    var _path: Path = Path()
    var lineWidth: CGFloat = 1
    init() {}
    init(rect: CGRect) { _path = Path(rect) }
    init(ovalIn rect: CGRect) { _path = Path(ellipseIn: rect) }
    init(cgPath: Path) { _path = cgPath }
    init(roundedRect rect: CGRect, cornerRadius: CGFloat) {
        _path = Path(roundedRect: rect, cornerRadius: cornerRadius)
    }
    init(roundedRect rect: CGRect, byRoundingCorners corners: UIRectCorner, cornerRadii: CGSize) {
        let r = cornerRadii.width
        let shape = UnevenRoundedRectangle(
            topLeadingRadius: corners.contains(.topLeft) ? r : 0,
            bottomLeadingRadius: corners.contains(.bottomLeft) ? r : 0,
            bottomTrailingRadius: corners.contains(.bottomRight) ? r : 0,
            topTrailingRadius: corners.contains(.topRight) ? r : 0
        )
        _path = Path(_shape: shape, in: rect)
    }
    init(arcCenter: CGPoint, radius: CGFloat, startAngle: CGFloat, endAngle: CGFloat, clockwise: Bool) {
        addArc(withCenter: arcCenter, radius: radius, startAngle: startAngle, endAngle: endAngle, clockwise: clockwise)
    }
    var cgPath: Path { _path }
    var bounds: CGRect { _path.boundingRect }
    var currentPoint: CGPoint { _path.currentPoint ?? .zero }
    func move(to point: CGPoint) { _path.move(to: point) }
    func addLine(to point: CGPoint) { _path.addLine(to: point) }
    func addQuadCurve(to point: CGPoint, controlPoint: CGPoint) { _path.addQuadCurve(to: point, control: controlPoint) }
    func addCurve(to point: CGPoint, controlPoint1: CGPoint, controlPoint2: CGPoint) {
        _path.addCurve(to: point, control1: controlPoint1, control2: controlPoint2)
    }
    func addArc(withCenter center: CGPoint, radius: CGFloat, startAngle: CGFloat, endAngle: CGFloat, clockwise: Bool) {
        // UIKit counts the direction as it looks on screen.
        _path.addArc(
            center: center, radius: radius, startAngle: Angle(radians: startAngle), endAngle: Angle(radians: endAngle),
            clockwise: !clockwise
        )
    }
    func close() { _path.closeSubpath() }
    func append(_ path: UIBezierPath) { _path.addPath(path._path) }
    func apply(_ transform: CGAffineTransform) { _path = _path.applying(transform) }
    func contains(_ point: CGPoint) -> Bool { _path.contains(point) }
}

extension CGRect {
    static var null: CGRect { CGRect(x: CGFloat.infinity, y: CGFloat.infinity, width: 0, height: 0) }
    static var infinite: CGRect { CGRect(x: -1e30, y: -1e30, width: 2e30, height: 2e30) }
    var isNull: Bool { origin.x == CGFloat.infinity }
    var standardized: CGRect { CGRect(x: minX, y: minY, width: width, height: height) }
    var integral: CGRect {
        let x = minX.rounded(.down), y = minY.rounded(.down)
        return CGRect(x: x, y: y, width: maxX.rounded(.up) - x, height: maxY.rounded(.up) - y)
    }
    func insetBy(dx: CGFloat, dy: CGFloat) -> CGRect {
        CGRect(x: minX + dx, y: minY + dy, width: max(0, width - 2 * dx), height: max(0, height - 2 * dy))
    }
    func inset(by insets: Any) -> CGRect {
        CGRect(
            x: minX + insets.left, y: minY + insets.top, width: width - insets.left - insets.right,
            height: height - insets.top - insets.bottom
        )
    }
    func offsetBy(dx: CGFloat, dy: CGFloat) -> CGRect {
        CGRect(x: minX + dx, y: minY + dy, width: width, height: height)
    }
    func union(_ r: CGRect) -> CGRect {
        if isNull { return r }
        if r.isNull { return self }
        let x = min(minX, r.minX), y = min(minY, r.minY)
        return CGRect(x: x, y: y, width: max(maxX, r.maxX) - x, height: max(maxY, r.maxY) - y)
    }
    func intersection(_ r: CGRect) -> CGRect {
        let x = max(minX, r.minX), y = max(minY, r.minY)
        let w = min(maxX, r.maxX) - x, h = min(maxY, r.maxY) - y
        return w < 0 || h < 0 ? CGRect.null : CGRect(x: x, y: y, width: w, height: h)
    }
    func intersects(_ r: CGRect) -> Bool { minX < r.maxX && r.minX < maxX && minY < r.maxY && r.minY < maxY }
    func contains(_ p: CGPoint) -> Bool { p.x >= minX && p.x < maxX && p.y >= minY && p.y < maxY }
    func contains(_ r: CGRect) -> Bool { r.minX >= minX && r.maxX <= maxX && r.minY >= minY && r.maxY <= maxY }
}

struct UIEdgeInsets: Hashable {
    var top: CGFloat = 0
    var left: CGFloat = 0
    var bottom: CGFloat = 0
    var right: CGFloat = 0
    static let zero = UIEdgeInsets()
}

/// The attributes of a part of a text.
struct AttributeContainer: Hashable {
    var foregroundColor: Color? = nil
    var backgroundColor: Color? = nil
    var font: Font? = nil
    var underlineStyle: Text.LineStyle? = nil
    var strikethroughStyle: Text.LineStyle? = nil
    var kern: CGFloat? = nil
    var tracking: CGFloat? = nil
    var baselineOffset: CGFloat? = nil
    var link: URL? = nil
    var inlinePresentationIntent: InlinePresentationIntent? = nil
    var paragraphStyle: Any? = nil
    init() {}
    init(_ attributes: [NSAttributedString.Key: Any]) {
        font = attributes[.font].map { Font($0) }
        foregroundColor = attributes[.foregroundColor].map { Color($0) }
    }
    mutating func merge(_ other: AttributeContainer) {
        if let v = other.foregroundColor { foregroundColor = v }
        if let v = other.backgroundColor { backgroundColor = v }
        if let v = other.font { font = v }
        if let v = other.underlineStyle { underlineStyle = v }
        if let v = other.strikethroughStyle { strikethroughStyle = v }
        if let v = other.kern { kern = v }
        if let v = other.tracking { tracking = v }
        if let v = other.baselineOffset { baselineOffset = v }
        if let v = other.link { link = v }
        if let v = other.inlinePresentationIntent { inlinePresentationIntent = v }
    }
}

struct InlinePresentationIntent: OptionSet {
    var rawValue: Int
    init(rawValue: Int) { self.rawValue = rawValue }
    static let emphasized = InlinePresentationIntent(rawValue: 1)
    static let stronglyEmphasized = InlinePresentationIntent(rawValue: 2)
    static let code = InlinePresentationIntent(rawValue: 4)
    static let strikethrough = InlinePresentationIntent(rawValue: 32)
}

/// A part of an attributed string: characters with the same attributes.
struct _AttributedPart: Hashable {
    var text: String
    var attributes: AttributeContainer = AttributeContainer()
}

/// Positions in an attributed string are numbers of characters.
struct AttributedString: Hashable, ExpressibleByStringLiteral {
    typealias Index = Int
    struct MarkdownParsingOptions {
        enum InterpretedSyntax { case full, inlineOnly, inlineOnlyPreservingWhitespace }
        enum FailurePolicy { case throwError, returnPartiallyParsedIfPossible }
        var interpretedSyntax: InterpretedSyntax = InterpretedSyntax.full
        var failurePolicy: FailurePolicy = FailurePolicy.throwError
        init(
            allowsExtendedAttributes: Bool = false, interpretedSyntax: InterpretedSyntax = InterpretedSyntax.full,
            failurePolicy: FailurePolicy = FailurePolicy.throwError, languageCode: String? = nil
        ) {
            self.interpretedSyntax = interpretedSyntax
            self.failurePolicy = failurePolicy
        }
    }
    struct Run {
        var attributes: AttributeContainer
        var range: Range<Int>
        var link: URL? { attributes.link }
        var foregroundColor: Color? { attributes.foregroundColor }
        var font: Font? { attributes.font }
        var inlinePresentationIntent: InlinePresentationIntent? { attributes.inlinePresentationIntent }
    }

    var _parts: [_AttributedPart] = []

    init() {}
    init(_ string: String, attributes: AttributeContainer = AttributeContainer()) {
        _parts = [_AttributedPart(text: "\(string)", attributes: attributes)]
    }
    init(_ string: NSAttributedString) { _parts = [_AttributedPart(text: string.string)] }
    init(stringLiteral value: String) { _parts = [_AttributedPart(text: value)] }
    init(localized key: String, bundle: Any? = nil, comment: Any? = nil) { _parse("\(key)", false) }
    init(markdown: String, options: MarkdownParsingOptions = MarkdownParsingOptions(), baseURL: URL? = nil) throws {
        _parse(markdown, options.interpretedSyntax == MarkdownParsingOptions.InterpretedSyntax.full)
    }

    mutating func _parse(_ markdown: String, _ blocks: Bool) {
        var parts: [_AttributedPart] = []
        for piece in _markdown(markdown, blocks) {
            var part = _AttributedPart(text: piece.0)
            let style: Int = piece.1
            var intent = 0
            if style & 2 != 0 { intent += 1 }
            if style & 1 != 0 { intent += 2 }
            if style & 4 != 0 { intent += 4 }
            if style & 8 != 0 { intent += 32 }
            if intent != 0 { part.attributes.inlinePresentationIntent = InlinePresentationIntent(rawValue: intent) }
            if let link = piece.2 { part.attributes.link = URL(string: link) }
            parts.append(part)
        }
        _parts = parts
    }

    /// The attributes every part has.
    var _common: AttributeContainer {
        _parts.first?.attributes ?? AttributeContainer()
    }

    var foregroundColor: Color? {
        get { _common.foregroundColor }
        set { for i in _parts.indices { _parts[i].attributes.foregroundColor = newValue } }
    }
    var backgroundColor: Color? {
        get { _common.backgroundColor }
        set { for i in _parts.indices { _parts[i].attributes.backgroundColor = newValue } }
    }
    var font: Font? {
        get { _common.font }
        set { for i in _parts.indices { _parts[i].attributes.font = newValue } }
    }
    var underlineStyle: Text.LineStyle? {
        get { _common.underlineStyle }
        set { for i in _parts.indices { _parts[i].attributes.underlineStyle = newValue } }
    }
    var strikethroughStyle: Text.LineStyle? {
        get { _common.strikethroughStyle }
        set { for i in _parts.indices { _parts[i].attributes.strikethroughStyle = newValue } }
    }
    var kern: CGFloat? {
        get { _common.kern }
        set { for i in _parts.indices { _parts[i].attributes.kern = newValue } }
    }
    var tracking: CGFloat? {
        get { _common.tracking }
        set { for i in _parts.indices { _parts[i].attributes.tracking = newValue } }
    }
    var baselineOffset: CGFloat? {
        get { _common.baselineOffset }
        set { for i in _parts.indices { _parts[i].attributes.baselineOffset = newValue } }
    }
    var link: URL? {
        get { _common.link }
        set { for i in _parts.indices { _parts[i].attributes.link = newValue } }
    }
    var inlinePresentationIntent: InlinePresentationIntent? {
        get { _common.inlinePresentationIntent }
        set { for i in _parts.indices { _parts[i].attributes.inlinePresentationIntent = newValue } }
    }
    var paragraphStyle: Any? {
        get { _common.paragraphStyle }
        set { for i in _parts.indices { _parts[i].attributes.paragraphStyle = newValue } }
    }

    /// The part of the string between two positions.
    subscript(range: Any) -> AttributedString {
        get {
            let r = _bounds(range)
            return _slice(r.0, r.1)
        }
        set {
            let r = _bounds(range)
            _parts = _slice(0, r.0)._parts + newValue._parts + _slice(r.1, endIndex)._parts
        }
    }
    func _bounds(_ range: Any) -> (Int, Int) {
        if let r = range as? Range<Int> { return (r.lowerBound, r.upperBound) }
        if let r = range as? ClosedRange<Int> { return (r.lowerBound, r.upperBound + 1) }
        if let r = range as? PartialRangeFrom<Int> { return (r.lowerBound, endIndex) }
        if let r = range as? PartialRangeUpTo<Int> { return (0, r.upperBound) }
        return (0, endIndex)
    }
    func _slice(_ from: Int, _ to: Int) -> AttributedString {
        var out = AttributedString()
        var at = 0
        for part in _parts {
            let count = part.text.count
            let low = max(from - at, 0)
            let high = min(to - at, count)
            if low < high {
                out._parts.append(
                    _AttributedPart(
                        text: String(part.text.dropFirst(low).prefix(high - low)), attributes: part.attributes))
            }
            at += count
        }
        return out
    }

    var _string: String { _parts.map { $0.text }.joined() }
    var characters: String {
        get { _string }
        set { _parts = [_AttributedPart(text: newValue, attributes: _common)] }
    }
    var unicodeScalars: String { _string }
    var description: String { _string }
    var startIndex: Int { 0 }
    var endIndex: Int { _string.count }
    func index(_ i: Int, offsetByCharacters distance: Int) -> Int { min(max(i + distance, 0), endIndex) }
    func index(afterCharacter i: Int) -> Int { min(i + 1, endIndex) }
    func index(beforeCharacter i: Int) -> Int { max(i - 1, 0) }
    var runs: [Run] {
        var out: [Run] = []
        var at = 0
        for part in _parts {
            let end = at + part.text.count
            out.append(Run(attributes: part.attributes, range: at..<end))
            at = end
        }
        return out
    }
    func range(of text: String, options: Any? = nil, locale: Any? = nil) -> Range<Int>? {
        let string = _string
        guard let found = options == nil ? string.range(of: text) : string.range(of: text, options: options)
        else { return nil }
        let start = string.distance(from: string.startIndex, to: found.lowerBound)
        return start..<(start + string.distance(from: found.lowerBound, to: found.upperBound))
    }
    mutating func append(_ other: AttributedString) { _parts += other._parts }
    mutating func insert(_ other: AttributedString, at i: Int) {
        _parts = _slice(0, i)._parts + other._parts + _slice(i, endIndex)._parts
    }
    mutating func removeSubrange(_ range: Any) {
        let r = _bounds(range)
        _parts = _slice(0, r.0)._parts + _slice(r.1, endIndex)._parts
    }
    mutating func replaceSubrange(_ range: Any, with other: AttributedString) { self[range] = other }
    mutating func mergeAttributes(_ attributes: AttributeContainer) {
        for i in _parts.indices { _parts[i].attributes.merge(attributes) }
    }
    mutating func setAttributes(_ attributes: AttributeContainer) {
        for i in _parts.indices { _parts[i].attributes = attributes }
    }
    func mergingAttributes(_ attributes: AttributeContainer) -> AttributedString {
        var copy = self
        copy.mergeAttributes(attributes)
        return copy
    }
    static func + (lhs: AttributedString, rhs: AttributedString) -> AttributedString {
        var out = lhs
        out.append(rhs)
        return out
    }
    static func += (lhs: inout AttributedString, rhs: AttributedString) { lhs.append(rhs) }
}

enum NSTextAlignment: Int { case left, center, right, justified, natural }
enum NSLineBreakMode: Int { case byWordWrapping, byCharWrapping, byClipping, byTruncatingHead, byTruncatingTail, byTruncatingMiddle }
enum NSWritingDirection: Int { case natural = -1, leftToRight, rightToLeft }

class NSParagraphStyle: NSObject {
    static let `default` = NSParagraphStyle()
    var alignment: NSTextAlignment = .natural
    var lineBreakMode: NSLineBreakMode = .byWordWrapping
    var baseWritingDirection: NSWritingDirection = .natural
    var lineSpacing: CGFloat = 0
    var paragraphSpacing: CGFloat = 0
    var paragraphSpacingBefore: CGFloat = 0
    var firstLineHeadIndent: CGFloat = 0
    var headIndent: CGFloat = 0
    var tailIndent: CGFloat = 0
    var minimumLineHeight: CGFloat = 0
    var maximumLineHeight: CGFloat = 0
    var lineHeightMultiple: CGFloat = 0
    var hyphenationFactor: Float = 0
    var tabStops: [Any] = []
    var defaultTabInterval: CGFloat = 0
    func mutableCopy() -> NSMutableParagraphStyle {
        let copy = NSMutableParagraphStyle()
        copy.setParagraphStyle(self)
        return copy
    }
}

class NSMutableParagraphStyle: NSParagraphStyle {
    func setParagraphStyle(_ style: NSParagraphStyle) {
        alignment = style.alignment
        lineBreakMode = style.lineBreakMode
        baseWritingDirection = style.baseWritingDirection
        lineSpacing = style.lineSpacing
        paragraphSpacing = style.paragraphSpacing
        headIndent = style.headIndent
        firstLineHeadIndent = style.firstLineHeadIndent
        tailIndent = style.tailIndent
        minimumLineHeight = style.minimumLineHeight
        maximumLineHeight = style.maximumLineHeight
        lineHeightMultiple = style.lineHeightMultiple
    }
}

class NSAttributedString: Hashable {
    struct Key: Hashable {
        var rawValue: String
        init(rawValue: String) { self.rawValue = rawValue }
        init(_ rawValue: String) { self.rawValue = rawValue }
        static let font = Key("NSFont")
        static let foregroundColor = Key("NSColor")
        static let backgroundColor = Key("NSBackgroundColor")
        static let kern = Key("NSKern")
        static let tracking = Key("CTTracking")
        static let ligature = Key("NSLigature")
        static let paragraphStyle = Key("NSParagraphStyle")
        static let underlineStyle = Key("NSUnderline")
        static let underlineColor = Key("NSUnderlineColor")
        static let strikethroughStyle = Key("NSStrikethrough")
        static let strikethroughColor = Key("NSStrikethroughColor")
        static let strokeColor = Key("NSStrokeColor")
        static let strokeWidth = Key("NSStrokeWidth")
        static let link = Key("NSLink")
        static let baselineOffset = Key("NSBaselineOffset")
        static let attachment = Key("NSAttachment")
        static let shadow = Key("NSShadow")
    }
    var string: String
    init() { self.string = "" }
    init(string: String, attributes: [NSAttributedString.Key: Any]? = nil) { self.string = string }
    init(attributedString: NSAttributedString) { string = attributedString.string }
    init(_ string: AttributedString) { self.string = string._string }
    var length: Int { string.utf16.count }
}

class NSMutableAttributedString: NSAttributedString {
    func append(_ other: NSAttributedString) { string += other.string }
    func addAttribute(_ name: NSAttributedString.Key, value: Any, range: NSRange) {}
    func addAttributes(_ attributes: [NSAttributedString.Key: Any], range: NSRange) {}
    func setAttributes(_ attributes: [NSAttributedString.Key: Any]?, range: NSRange) {}
}
