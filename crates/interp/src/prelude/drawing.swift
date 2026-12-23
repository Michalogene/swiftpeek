// SwiftPeek interpreter prelude: `Path` and `CGAffineTransform` (ADR-0032).
//
// A path is a list of elements; the runtime turns them into an outline when the view has its
// frame (`crates/runtime/src/shapes.rs` reads the first stored property of `Path`). Arcs,
// ellipses, rounded rectangles and nested paths stay as they are until then.

struct CGAffineTransform: Hashable, Codable {
    var a: CGFloat = 1
    var b: CGFloat = 0
    var c: CGFloat = 0
    var d: CGFloat = 1
    var tx: CGFloat = 0
    var ty: CGFloat = 0

    static let identity = CGAffineTransform()

    init() {}

    init(a: CGFloat, b: CGFloat, c: CGFloat, d: CGFloat, tx: CGFloat, ty: CGFloat) {
        self.a = a
        self.b = b
        self.c = c
        self.d = d
        self.tx = tx
        self.ty = ty
    }

    init(_ a: CGFloat, _ b: CGFloat, _ c: CGFloat, _ d: CGFloat, _ tx: CGFloat, _ ty: CGFloat) {
        self.init(a: a, b: b, c: c, d: d, tx: tx, ty: ty)
    }

    init(translationX x: CGFloat, y: CGFloat) {
        tx = x
        ty = y
    }

    init(scaleX x: CGFloat, y: CGFloat) {
        a = x
        d = y
    }

    init(rotationAngle angle: CGFloat) {
        a = cos(angle)
        b = sin(angle)
        c = -b
        d = a
    }

    var isIdentity: Bool { self == CGAffineTransform.identity }

    /// `self`, then `t`.
    func concatenating(_ t: CGAffineTransform) -> CGAffineTransform {
        CGAffineTransform(
            a: a * t.a + b * t.c,
            b: a * t.b + b * t.d,
            c: c * t.a + d * t.c,
            d: c * t.b + d * t.d,
            tx: tx * t.a + ty * t.c + t.tx,
            ty: tx * t.b + ty * t.d + t.ty
        )
    }

    func translatedBy(x: CGFloat, y: CGFloat) -> CGAffineTransform {
        CGAffineTransform(translationX: x, y: y).concatenating(self)
    }

    func scaledBy(x: CGFloat, y: CGFloat) -> CGAffineTransform {
        CGAffineTransform(scaleX: x, y: y).concatenating(self)
    }

    func rotated(by angle: CGFloat) -> CGAffineTransform {
        CGAffineTransform(rotationAngle: angle).concatenating(self)
    }

    func inverted() -> CGAffineTransform {
        let det = a * d - b * c
        if det == 0 { return self }
        return CGAffineTransform(
            a: d / det,
            b: -b / det,
            c: -c / det,
            d: a / det,
            tx: (c * ty - d * tx) / det,
            ty: (b * tx - a * ty) / det
        )
    }

    func _apply(_ p: CGPoint) -> CGPoint {
        CGPoint(x: a * p.x + c * p.y + tx, y: b * p.x + d * p.y + ty)
    }
}

extension CGPoint {
    func applying(_ t: CGAffineTransform) -> CGPoint { t._apply(self) }
}

extension Angle {
    static func + (lhs: Angle, rhs: Angle) -> Angle { .radians(lhs.radians + rhs.radians) }
    static func - (lhs: Angle, rhs: Angle) -> Angle { .radians(lhs.radians - rhs.radians) }
    static func * (lhs: Angle, rhs: Double) -> Angle { .radians(lhs.radians * rhs) }
    static func * (lhs: Double, rhs: Angle) -> Angle { .radians(lhs * rhs.radians) }
    static func / (lhs: Angle, rhs: Double) -> Angle { .radians(lhs.radians / rhs) }
    static prefix func - (angle: Angle) -> Angle { .radians(-angle.radians) }
    static func += (lhs: inout Angle, rhs: Angle) { lhs = lhs + rhs }
    static func -= (lhs: inout Angle, rhs: Angle) { lhs = lhs - rhs }
}

extension CGSize {
    func applying(_ t: CGAffineTransform) -> CGSize {
        CGSize(width: t.a * width + t.c * height, height: t.b * width + t.d * height)
    }
}

extension CGRect {
    func applying(_ t: CGAffineTransform) -> CGRect {
        _boundingBox([
            CGPoint(x: minX, y: minY).applying(t), CGPoint(x: maxX, y: minY).applying(t),
            CGPoint(x: minX, y: maxY).applying(t), CGPoint(x: maxX, y: maxY).applying(t),
        ])
    }
}

func _boundingBox(_ points: [CGPoint]) -> CGRect {
    guard let first = points.first else { return .null }
    var x0 = first.x, y0 = first.y, x1 = first.x, y1 = first.y
    for p in points {
        x0 = min(x0, p.x)
        y0 = min(y0, p.y)
        x1 = max(x1, p.x)
        y1 = max(y1, p.y)
    }
    return CGRect(x: x0, y: y0, width: x1 - x0, height: y1 - y0)
}

struct Path: Shape, Equatable, LosslessStringConvertible {
    var _elements: [Element] = []

    /// The public cases are SwiftUI's; the others are resolved by the runtime (angles in
    /// turns).
    enum Element: Equatable {
        case move(to: CGPoint)
        case line(to: CGPoint)
        case quadCurve(to: CGPoint, control: CGPoint)
        case curve(to: CGPoint, control1: CGPoint, control2: CGPoint)
        case closeSubpath
        case arc(CGPoint, CGFloat, Double, Double, Bool)
        case relativeArc(CGPoint, CGFloat, Double, Double)
        case tangentArc(CGPoint, CGPoint, CGFloat)
        case shape(Any, CGRect)
        case path(Path, CGAffineTransform)
        case trimmed(Path, CGFloat, CGFloat)
        case stroked(Path, StrokeStyle)
    }

    init() {}

    init(_ callback: (inout Path) -> Void) {
        var path = Path()
        callback(&path)
        _elements = path._elements
    }

    init(_ rect: CGRect) {
        _elements = [Element.shape(Rectangle(), rect)]
    }

    init(_ path: Path) {
        _elements = path._elements
    }

    init(roundedRect rect: CGRect, cornerRadius: CGFloat, style: RoundedCornerStyle = .continuous) {
        _elements = [Element.shape(RoundedRectangle(cornerRadius: cornerRadius, style: style), rect)]
    }

    init(roundedRect rect: CGRect, cornerSize: CGSize, style: RoundedCornerStyle = .continuous) {
        _elements = [Element.shape(RoundedRectangle(cornerRadius: cornerSize.width, style: style), rect)]
    }

    init(ellipseIn rect: CGRect) {
        _elements = [Element.shape(Ellipse(), rect)]
    }

    init(_shape shape: Any, in rect: CGRect) {
        _elements = [Element.shape(shape, rect)]
    }

    func path(in rect: CGRect) -> Path { self }

    var cgPath: Path { self }
    var isEmpty: Bool { _elements.isEmpty }
    var description: String { "Path" }

    mutating func move(to end: CGPoint) { _elements.append(Element.move(to: end)) }
    mutating func addLine(to end: CGPoint) { _elements.append(Element.line(to: end)) }
    mutating func addQuadCurve(to end: CGPoint, control: CGPoint) {
        _elements.append(Element.quadCurve(to: end, control: control))
    }
    mutating func addCurve(to end: CGPoint, control1: CGPoint, control2: CGPoint) {
        _elements.append(Element.curve(to: end, control1: control1, control2: control2))
    }
    mutating func closeSubpath() { _elements.append(Element.closeSubpath) }

    mutating func addRect(_ rect: CGRect, transform: CGAffineTransform = .identity) {
        _add(Path(rect), transform)
    }
    mutating func addRects(_ rects: [CGRect], transform: CGAffineTransform = .identity) {
        for rect in rects { _add(Path(rect), transform) }
    }
    mutating func addRoundedRect(
        in rect: CGRect, cornerSize: CGSize, style: RoundedCornerStyle = .continuous,
        transform: CGAffineTransform = .identity
    ) {
        _add(Path(roundedRect: rect, cornerSize: cornerSize, style: style), transform)
    }
    mutating func addRoundedRect(
        in rect: CGRect, cornerRadii: RectangleCornerRadii, style: RoundedCornerStyle = .continuous,
        transform: CGAffineTransform = .identity
    ) {
        _add(Path(_shape: UnevenRoundedRectangle(cornerRadii: cornerRadii, style: style), in: rect), transform)
    }
    mutating func addEllipse(in rect: CGRect, transform: CGAffineTransform = .identity) {
        _add(Path(ellipseIn: rect), transform)
    }
    mutating func addLines(_ lines: [CGPoint]) {
        for (i, p) in lines.enumerated() {
            if i == 0 { move(to: p) } else { addLine(to: p) }
        }
    }
    mutating func addArc(
        center: CGPoint, radius: CGFloat, startAngle: Angle, endAngle: Angle, clockwise: Bool,
        transform: CGAffineTransform = .identity
    ) {
        let arc = Element.arc(center, radius, startAngle.degrees / 360, endAngle.degrees / 360, clockwise)
        if transform.isIdentity {
            _elements.append(arc)
        } else {
            var path = Path()
            path._elements = [arc]
            _add(path, transform)
        }
    }
    mutating func addRelativeArc(
        center: CGPoint, radius: CGFloat, startAngle: Angle, delta: Angle,
        transform: CGAffineTransform = .identity
    ) {
        _elements.append(Element.relativeArc(center, radius, startAngle.degrees / 360, delta.degrees / 360))
    }
    mutating func addArc(
        tangent1End: CGPoint, tangent2End: CGPoint, radius: CGFloat,
        transform: CGAffineTransform = .identity
    ) {
        _elements.append(Element.tangentArc(tangent1End, tangent2End, radius))
    }
    mutating func addPath(_ path: Path, transform: CGAffineTransform = .identity) {
        _add(path, transform)
    }

    mutating func _add(_ path: Path, _ transform: CGAffineTransform) {
        if transform.isIdentity {
            _elements.append(contentsOf: path._elements)
        } else {
            _elements.append(Element.path(path, transform))
        }
    }

    func applying(_ transform: CGAffineTransform) -> Path {
        var path = Path()
        path._elements = [Element.path(self, transform)]
        return path
    }

    func offsetBy(dx: CGFloat, dy: CGFloat) -> Path {
        applying(CGAffineTransform(translationX: dx, y: dy))
    }

    func trimmedPath(from: CGFloat, to: CGFloat) -> Path {
        var path = Path()
        path._elements = [Element.trimmed(self, from, to)]
        return path
    }

    func strokedPath(_ style: StrokeStyle) -> Path {
        var path = Path()
        path._elements = [Element.stroked(self, style)]
        return path
    }

    func forEach(_ body: (Path.Element) -> Void) {
        for element in _elements { body(element) }
    }

    var currentPoint: CGPoint? {
        var start: CGPoint? = nil
        var at: CGPoint? = nil
        for element in _elements {
            switch element {
            case .move(let p):
                at = p
                start = p
            case .line(let p): at = p
            case .quadCurve(let p, _): at = p
            case .curve(let p, _, _): at = p
            case .closeSubpath: at = start
            case .arc(let c, let r, _, let end, _): at = _onCircle(c, r, end)
            case .relativeArc(let c, let r, let start, let delta): at = _onCircle(c, r, start + delta)
            case .tangentArc(_, let p, _): at = p
            case .shape(_, let rect):
                at = CGPoint(x: rect.minX, y: rect.minY)
                start = at
            case .path(let path, let t): at = path.currentPoint?.applying(t)
            case .trimmed(let path, _, _): at = path.currentPoint
            case .stroked(let path, _): at = path.currentPoint
            }
        }
        return at
    }

    var boundingRect: CGRect { _boundingBox(_points) }

    /// Points whose box is the path's (control points stand for the curves).
    var _points: [CGPoint] {
        var out: [CGPoint] = []
        for element in _elements {
            switch element {
            case .move(let p): out.append(p)
            case .line(let p): out.append(p)
            case .quadCurve(let p, let c): out += [p, c]
            case .curve(let p, let a, let b): out += [p, a, b]
            case .closeSubpath: break
            case .arc(let c, let r, let start, let end, let clockwise):
                var from = clockwise ? end : start
                var to = clockwise ? start : end
                while to < from { to += 1 }
                out += _arcPoints(c, r, from, min(to, from + 1))
            case .relativeArc(let c, let r, let start, let delta):
                out += _arcPoints(c, r, min(start, start + delta), max(start, start + delta))
            case .tangentArc(let a, let b, _): out += [a, b]
            case .shape(_, let r):
                out += [CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.maxX, y: r.maxY)]
            case .path(let path, let t): out += path._points.map { $0.applying(t) }
            case .trimmed(let path, _, _): out += path._points
            case .stroked(let path, _): out += path._points
            }
        }
        return out
    }

    /// Whether `p` is inside (curves as their control polygon).
    func contains(_ p: CGPoint, eoFill: Bool = false) -> Bool {
        if _elements.count == 1, case .shape(_, let r) = _elements[0] {
            return r.contains(p)
        }
        let points = _points
        var inside = false
        var j = points.count - 1
        for i in 0..<points.count {
            let a = points[i], b = points[j]
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside.toggle()
            }
            j = i
        }
        return inside
    }
}

func _onCircle(_ c: CGPoint, _ r: CGFloat, _ turns: Double) -> CGPoint {
    CGPoint(x: c.x + r * cos(turns * 2 * .pi), y: c.y + r * sin(turns * 2 * .pi))
}

func _arcPoints(_ c: CGPoint, _ r: CGFloat, _ from: Double, _ to: Double) -> [CGPoint] {
    var out = [_onCircle(c, r, from), _onCircle(c, r, to)]
    var quarter = (from * 4).rounded(.up)
    while quarter < to * 4 {
        out.append(_onCircle(c, r, quarter / 4))
        quarter += 1
    }
    return out
}

extension Shape {
    func path(in rect: CGRect) -> Path { Path(_shape: self, in: rect) }
}

// MARK: - Vectors

struct SIMD2: Equatable, Hashable {
    var x: Double
    var y: Double
    static let zero = SIMD2(0, 0)
    static let one = SIMD2(1, 1)
    init(_ x: Double, _ y: Double) {
        self.x = x
        self.y = y
    }
    init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }
    init(repeating value: Double) {
        x = value
        y = value
    }
    static func + (lhs: SIMD2, rhs: SIMD2) -> SIMD2 { SIMD2(lhs.x + rhs.x, lhs.y + rhs.y) }
    static func - (lhs: SIMD2, rhs: SIMD2) -> SIMD2 { SIMD2(lhs.x - rhs.x, lhs.y - rhs.y) }
    static func * (lhs: SIMD2, rhs: Double) -> SIMD2 { SIMD2(lhs.x * rhs, lhs.y * rhs) }
    static func / (lhs: SIMD2, rhs: Double) -> SIMD2 { SIMD2(lhs.x / rhs, lhs.y / rhs) }
}
