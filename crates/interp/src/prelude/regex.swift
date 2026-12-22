// Regular expressions (ADR-0033): the values around the engine in `regex.rs`.

struct Regex<Output> {
    var _pattern: String
    var _flags = ""
    var _untyped = false

    init(_pattern: String, _flags: String = "") {
        self._pattern = _pattern
        self._flags = _flags
    }
    init(_ pattern: String) throws {
        if let error = _regexError(pattern, "") { throw _RegexError(message: error) }
        _pattern = pattern
        _untyped = true
    }
    init(_ pattern: String, as output: Any) throws {
        if let error = _regexError(pattern, "") { throw _RegexError(message: error) }
        _pattern = pattern
    }
    init(verbatim text: String) {
        _pattern = text
        _flags = "q"
    }

    func _with(_ flag: String, _ on: Bool) -> Regex {
        var copy = self
        copy._flags = _flags.replacingOccurrences(of: flag, with: "") + (on ? flag : "")
        return copy
    }
    func ignoresCase(_ on: Bool = true) -> Regex { _with("i", on) }
    func dotMatchesNewlines(_ on: Bool = true) -> Regex { _with("s", on) }
    func anchorsMatchLineEndings(_ on: Bool = true) -> Regex { _with("m", on) }
    func asciiOnlyDigits(_ on: Bool = true) -> Regex { self }
    func asciiOnlyWordCharacters(_ on: Bool = true) -> Regex { self }
    func asciiOnlyWhitespace(_ on: Bool = true) -> Regex { self }
    func wholeMatch(in text: String) throws -> _RegexMatch? { text.wholeMatch(of: self) }
    func firstMatch(in text: String) throws -> _RegexMatch? { text.firstMatch(of: self) }
    func prefixMatch(in text: String) throws -> _RegexMatch? { text.prefixMatch(of: self) }
}

struct _RegexError: LocalizedError {
    var message: String
    var errorDescription: String? { message }
}

struct _RegexMatch {
    var output: Any
    var range: Range<Int>
    subscript(index: Any) -> Any { output[index] }
}

struct _RegexElement {
    var substring: String?
    var range: Range<Int>?
    var name: String?
    var value: Any? { substring }
}

struct AnyRegexOutput {
    var _elements: [_RegexElement]
    var count: Int { _elements.count }
    subscript(index: Int) -> _RegexElement { _elements[index] }
    subscript(name: String) -> _RegexElement? { _elements.first { $0.name == name } }
}

// Foundation. Ranges count characters, not UTF-16 units.

struct NSRange: Hashable {
    var location = 0
    var length = 0
    init() {}
    init(location: Int, length: Int) {
        self.location = location
        self.length = length
    }
    init(_ range: Range<Int>) {
        location = range.lowerBound
        length = range.upperBound - range.lowerBound
    }
    init(_ range: Any, in text: String) {
        let part = _bounds(range, text.count)
        location = part.lowerBound
        length = part.upperBound - part.lowerBound
    }
    var lowerBound: Int { location }
    var upperBound: Int { location + length }
    func contains(_ index: Int) -> Bool { index >= location && index < location + length }
}

func _bounds(_ range: Any, _ count: Int) -> Range<Int> {
    let all = Array(0..<count)[range]
    return (all.first ?? count)..<((all.last ?? count - 1) + 1)
}

func NSMakeRange(_ location: Int, _ length: Int) -> NSRange { NSRange(location: location, length: length) }
func NSMaxRange(_ range: NSRange) -> Int { range.upperBound }

class NSTextCheckingResult: NSObject {
    var range: NSRange
    var _groups: [Any]
    init(_groups: [Any]) {
        self._groups = _groups
        self.range = NSTextCheckingResult._range(_groups[0])
    }
    static func _range(_ pair: Any?) -> NSRange {
        guard let pair = pair as? [Int] else { return NSRange(location: NSNotFound, length: 0) }
        return NSRange(location: pair[0], length: pair[1] - pair[0])
    }
    var numberOfRanges: Int { _groups.count }
    func range(at index: Int) -> NSRange { NSTextCheckingResult._range(_groups[index]) }
}

class NSRegularExpression: NSObject {
    struct Options: OptionSet {
        let rawValue: Int
        static let caseInsensitive = Options(rawValue: 1)
        static let allowCommentsAndWhitespace = Options(rawValue: 2)
        static let ignoreMetacharacters = Options(rawValue: 4)
        static let dotMatchesLineSeparators = Options(rawValue: 8)
        static let anchorsMatchLines = Options(rawValue: 16)
        static let useUnixLineSeparators = Options(rawValue: 32)
        static let useUnicodeWordBoundaries = Options(rawValue: 64)
    }
    struct MatchingOptions: OptionSet {
        let rawValue: Int
        static let anchored = MatchingOptions(rawValue: 4)
        static let withoutAnchoringBounds = MatchingOptions(rawValue: 16)
    }

    let pattern: String
    let options: Options
    var _flags: String

    init(pattern: String, options: Options = []) throws {
        var flags = ""
        if options.contains(.caseInsensitive) { flags += "i" }
        if options.contains(.allowCommentsAndWhitespace) { flags += "x" }
        if options.contains(.ignoreMetacharacters) { flags += "q" }
        if options.contains(.dotMatchesLineSeparators) { flags += "s" }
        if options.contains(.anchorsMatchLines) { flags += "m" }
        if let error = _regexError(pattern, flags) { throw _RegexError(message: error) }
        self.pattern = pattern
        self.options = options
        _flags = flags
    }

    func _find(_ text: String, _ range: NSRange, _ limit: Int) -> [NSTextCheckingResult] {
        _regexFind(pattern, _flags, text, range.location, range.upperBound, limit).map { NSTextCheckingResult(_groups: $0) }
    }
    func matches(in string: String, options: MatchingOptions = [], range: NSRange) -> [NSTextCheckingResult] {
        _find(string, range, Int.max)
    }
    func firstMatch(in string: String, options: MatchingOptions = [], range: NSRange) -> NSTextCheckingResult? {
        _find(string, range, 1).first
    }
    func numberOfMatches(in string: String, options: MatchingOptions = [], range: NSRange) -> Int {
        _find(string, range, Int.max).count
    }
    func rangeOfFirstMatch(in string: String, options: MatchingOptions = [], range: NSRange) -> NSRange {
        _find(string, range, 1).first?.range ?? NSRange(location: NSNotFound, length: 0)
    }
    func enumerateMatches(in string: String, options: MatchingOptions = [], range: NSRange, using block: (NSTextCheckingResult?, Any, Any) -> Void) {
        for match in _find(string, range, Int.max) { block(match, 0, 0) }
    }
    func stringByReplacingMatches(in string: String, options: MatchingOptions = [], range: NSRange, withTemplate template: String) -> String {
        var out = ""
        var done = 0
        for match in _find(string, range, Int.max) {
            out += string.substring(with: done..<match.range.location)
            out += _regexExpand(template, string, match._groups)
            done = match.range.upperBound
        }
        return out + string.substring(with: done..<string.count)
    }
    static func escapedPattern(for string: String) -> String {
        string.map { "\\^$.|?*+()[]{}/".contains($0) ? "\\\($0)" : "\($0)" }.joined()
    }
    static func escapedTemplate(for string: String) -> String {
        string.map { "\\$".contains($0) ? "\\\($0)" : "\($0)" }.joined()
    }
}

// `NSPredicate(format: "SELF MATCHES %@", pattern)`: the operators on one string. Other
// formats (Core Data requests) hold for every value.
class NSPredicate: NSObject {
    var predicateFormat: String
    var _arguments: [Any]
    var _block: ((Any?, Any?) -> Bool)?
    init(format: String, _ arguments: Any...) {
        predicateFormat = format
        _arguments = arguments
    }
    init(format: String, argumentArray: [Any]?) {
        predicateFormat = format
        _arguments = argumentArray ?? []
    }
    init(value: Bool) {
        predicateFormat = value ? "TRUEPREDICATE" : "FALSEPREDICATE"
        _arguments = []
    }
    init(block: @escaping (Any?, Any?) -> Bool) {
        predicateFormat = "BLOCKPREDICATE"
        _arguments = []
        _block = block
    }
    func evaluate(with object: Any?) -> Bool {
        if let _block { return _block(object, nil) }
        if predicateFormat == "FALSEPREDICATE" { return false }
        let words = predicateFormat.split(separator: " ").map { String($0) }
        guard words.count == 3, words[0].uppercased() == "SELF", let text = object as? String else { return true }
        let quoted = words[2].trimmingCharacters(in: CharacterSet(charactersIn: "'\""))
        let other = words[2] == "%@" ? "\(_arguments.first ?? "")" : quoted
        let parts = words[1].uppercased().split(separator: "[").map { String($0) }
        let flag = parts.count > 1 && parts[1].contains("C") ? "i" : ""
        let (a, b) = flag == "i" ? (text.lowercased(), other.lowercased()) : (text, other)
        switch parts[0] {
        case "MATCHES":
            return text.wholeMatch(of: Regex(_pattern: other, _flags: flag)) != nil
        case "CONTAINS": return a.contains(b)
        case "BEGINSWITH": return a.hasPrefix(b)
        case "ENDSWITH": return a.hasSuffix(b)
        case "==", "=": return a == b
        case "!=": return a != b
        default: return true
        }
    }
}
