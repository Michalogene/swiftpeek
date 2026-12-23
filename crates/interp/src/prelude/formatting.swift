// Formatters, measurements and localization (ADR-0030). The texts are made in `formatters.rs`,
// `dates.rs` and `measure.rs`.

// Localization: no strings file is read, the key is the text.

func NSLocalizedString(_ key: String, tableName: String? = nil, bundle: Any? = nil, value: String = "", comment: String = "") -> String {
    value.isEmpty ? key : value
}

extension String {
    typealias LocalizationValue = String

    static func localizedStringWithFormat(_ format: String, _ arguments: Any...) -> String {
        String(format: format, arguments: arguments)
    }

    enum Encoding {
        case utf8, ascii, unicode, utf16, utf16BigEndian, utf16LittleEndian, utf32, isoLatin1, isoLatin2
        case windowsCP1252, macOSRoman, nonLossyASCII, shiftJIS
    }
    struct CompareOptions: OptionSet {
        let rawValue: Int
        static let caseInsensitive = CompareOptions(rawValue: 1)
        static let literal = CompareOptions(rawValue: 2)
        static let backwards = CompareOptions(rawValue: 4)
        static let anchored = CompareOptions(rawValue: 8)
        static let numeric = CompareOptions(rawValue: 64)
        static let diacriticInsensitive = CompareOptions(rawValue: 128)
        static let regularExpression = CompareOptions(rawValue: 1024)
    }
}

extension Date {
    mutating func addTimeInterval(_ interval: TimeInterval) { self = addingTimeInterval(interval) }
}

// The bytes stay as they are: nothing measures them.
extension Data {
    func compressed(using algorithm: Any) throws -> Data { self }
    func decompressed(using algorithm: Any) throws -> Data { self }
}

// Sizes as if every value took a word.
enum MemoryLayout<T> {
    static var size: Int { 8 }
    static var stride: Int { 8 }
    static var alignment: Int { 8 }
}

extension Data {
    struct Base64EncodingOptions: OptionSet { let rawValue: Int }
    struct WritingOptions: OptionSet {
        let rawValue: Int
        static let atomic = WritingOptions(rawValue: 1)
        static let completeFileProtection = WritingOptions(rawValue: 2)
    }
    struct ReadingOptions: OptionSet {
        let rawValue: Int
        static let mappedIfSafe = ReadingOptions(rawValue: 1)
        static let alwaysMapped = ReadingOptions(rawValue: 8)
    }
}

extension Text {
    init(_ subject: Any, formatter: Any) {
        self.init(verbatim: formatter.string(for: subject) ?? "")
    }
}

// `Decimal`.

extension Decimal {
    enum RoundingMode { case plain, down, up, bankers }
}

extension NSDecimalNumber {
    enum RoundingMode { case plain, down, up, bankers }
}

func NSDecimalRound(_ result: inout Decimal, _ number: inout Decimal, _ scale: Int, _ mode: NSDecimalNumber.RoundingMode) {
    switch mode {
    case .up: result = _roundDecimal(number, scale, "up")
    case .down: result = _roundDecimal(number, scale, "down")
    case .bankers: result = _roundDecimal(number, scale, "bankers")
    default: result = _roundDecimal(number, scale, "plain")
    }
}

// Formatters.

class Formatter {
    enum Context { case unknown, dynamic, standalone, listItem, beginningOfSentence, middleOfSentence }
    enum UnitStyle { case short, medium, long }
    init() {}
    func string(for object: Any?) -> String? {
        object == nil ? nil : "\(object!)"
    }
}

func _localeID(_ locale: Any?) -> String {
    locale == nil ? "" : locale!.identifier
}

class NumberFormatter: Formatter {
    enum Style { case none, decimal, currency, percent, scientific, spellOut, ordinal, currencyISOCode, currencyPlural, currencyAccounting }
    enum RoundingMode { case ceiling, floor, down, up, halfEven, halfDown, halfUp }

    var numberStyle: Style = .none
    var locale: Locale?
    var currencyCode: String?
    var currencySymbol: String?
    var minimumFractionDigits: Int?
    var maximumFractionDigits: Int?
    var minimumIntegerDigits: Int = 0
    var maximumIntegerDigits: Int = 42
    var usesGroupingSeparator: Bool?
    var groupingSeparator: String?
    var decimalSeparator: String?
    var groupingSize: Int = 3
    var positivePrefix: String = ""
    var negativePrefix: String = "-"
    var positiveSuffix: String = ""
    var negativeSuffix: String = ""
    var percentSymbol: String = "%"
    var zeroSymbol: String?
    var nilSymbol: String = ""
    var roundingMode: RoundingMode = .halfEven
    var multiplier: Any?
    var allowsFloats = true
    var alwaysShowsDecimalSeparator = false
    var usesSignificantDigits = false
    var minimumSignificantDigits = 0
    var maximumSignificantDigits = 0
    var isLenient = false
    var generatesDecimalNumbers = false
    var minimum: Any?
    var maximum: Any?

    override init() { super.init() }

    func _rounded(_ value: Any, _ places: Int) -> Any {
        switch roundingMode {
        case .down: return _roundDecimal(value, places, "down")
        case .up: return _roundDecimal(value, places, "up")
        case .halfUp: return _roundDecimal(value, places, "plain")
        case .floor: return _roundDecimal(value, places, value < 0 ? "up" : "down")
        case .ceiling: return _roundDecimal(value, places, value < 0 ? "down" : "up")
        default: return value
        }
    }

    func string(from number: Any) -> String? {
        if number == nil { return nilSymbol }
        if let zeroSymbol, number == 0 { return zeroSymbol }
        let id = _localeID(locale)
        let least = minimumFractionDigits ?? 0
        var text = ""
        switch numberStyle {
        case .currency, .currencyISOCode, .currencyPlural, .currencyAccounting:
            let value = maximumFractionDigits == nil ? number : _rounded(number, maximumFractionDigits!)
            text = _formatMoney(
                value, currencyCode ?? "USD", currencySymbol ?? "", minimumFractionDigits ?? maximumFractionDigits.map { min($0, 2) },
                maximumFractionDigits, usesGroupingSeparator ?? true, id
            )
        case .percent:
            text = _formatPercent(number, least, maximumFractionDigits ?? least, id)
        case .spellOut:
            text = _spellOut(number)
        case .ordinal:
            text = _ordinal(number.intValue)
        case .scientific:
            text = String(format: "%gE0", number.doubleValue)
        case .decimal:
            let most = max(maximumFractionDigits ?? 3, least)
            text = _formatDecimal(_rounded(number, most), minimumIntegerDigits, least, most, usesGroupingSeparator ?? true, id)
        default:
            let most = max(maximumFractionDigits ?? 0, least)
            text = _formatDecimal(_rounded(number, most), minimumIntegerDigits, least, most, usesGroupingSeparator ?? false, id)
        }
        if let groupingSeparator { text = text.replacingOccurrences(of: ",", with: groupingSeparator) }
        if let decimalSeparator { text = text.replacingOccurrences(of: ".", with: decimalSeparator) }
        if number >= 0 { return positivePrefix + text + positiveSuffix }
        return text + negativeSuffix
    }
    override func string(for object: Any?) -> String? { string(from: object) }
    func number(from string: String) -> Any? {
        let value = _parseNumber(string, _localeID(locale))
        return numberStyle == .percent && value != nil ? value! / 100.0 : value
    }
    static func localizedString(from number: Any, number style: Style) -> String {
        let formatter = NumberFormatter()
        formatter.numberStyle = style
        return formatter.string(from: number) ?? ""
    }
}

class DateFormatter: Formatter {
    enum Style { case none, short, medium, long, full }

    var dateStyle: Style = .none
    var timeStyle: Style = .none
    var dateFormat: String?
    var locale: Locale?
    var timeZone: TimeZone?
    var calendar: Calendar?
    var doesRelativeDateFormatting = false
    var isLenient = false
    var formattingContext: Formatter.Context = .unknown
    var defaultDate: Date?
    var amSymbol: String?
    var pmSymbol: String?

    override init() { super.init() }

    func string(from date: Date) -> String {
        let id = _localeID(locale)
        if let dateFormat, !dateFormat.isEmpty {
            var text = _formatDate(date, dateFormat, id)
            if let amSymbol { text = text.replacingOccurrences(of: "AM", with: amSymbol) }
            if let pmSymbol { text = text.replacingOccurrences(of: "PM", with: pmSymbol) }
            return text
        }
        if doesRelativeDateFormatting {
            let calendar = Calendar.current
            let day = calendar.isDateInToday(date) ? "Today"
                : calendar.isDateInYesterday(date) ? "Yesterday"
                : calendar.isDateInTomorrow(date) ? "Tomorrow" : ""
            if !day.isEmpty && dateStyle != .none {
                if timeStyle == .none { return day }
                return day + " at " + _formatDateStyles(date, "none", "\(timeStyle)", id)
            }
        }
        return _formatDateStyles(date, "\(dateStyle)", "\(timeStyle)", id)
    }
    override func string(for object: Any?) -> String? {
        object == nil ? nil : string(from: object as! Date)
    }
    func date(from string: String) -> Date? {
        let id = _localeID(locale)
        if let dateFormat, !dateFormat.isEmpty { return _parseDate(string, dateFormat, id) }
        let pattern = dateStyle == .none ? "h:mm a" : "M/d/yy"
        return _parseDate(string, timeStyle == .none || dateStyle == .none ? pattern : pattern + ", h:mm a", id)
    }
    func setLocalizedDateFormatFromTemplate(_ template: String) {
        dateFormat = _dateTemplate(template, _localeID(locale))
    }
    static func dateFormat(fromTemplate template: String, options: Int = 0, locale: Any?) -> String? {
        _dateTemplate(template, _localeID(locale))
    }
    static func localizedString(from date: Date, dateStyle: Style, timeStyle: Style) -> String {
        _formatDateStyles(date, "\(dateStyle)", "\(timeStyle)", "")
    }
    var weekdaySymbols: [String] { Calendar.current.weekdaySymbols }
    var shortWeekdaySymbols: [String] { Calendar.current.shortWeekdaySymbols }
    var veryShortWeekdaySymbols: [String] { Calendar.current.veryShortWeekdaySymbols }
    var monthSymbols: [String] { Calendar.current.monthSymbols }
    var shortMonthSymbols: [String] { Calendar.current.shortMonthSymbols }
}

class ISO8601DateFormatter: Formatter {
    struct Options: OptionSet {
        let rawValue: Int
        static let withYear = Options(rawValue: 1)
        static let withMonth = Options(rawValue: 2)
        static let withWeekOfYear = Options(rawValue: 4)
        static let withDay = Options(rawValue: 16)
        static let withTime = Options(rawValue: 32)
        static let withTimeZone = Options(rawValue: 64)
        static let withSpaceBetweenDateAndTime = Options(rawValue: 128)
        static let withDashSeparatorInDate = Options(rawValue: 256)
        static let withColonSeparatorInTime = Options(rawValue: 512)
        static let withColonSeparatorInTimeZone = Options(rawValue: 1024)
        static let withFractionalSeconds = Options(rawValue: 2048)
        static let withFullDate = Options(rawValue: 275)
        static let withFullTime = Options(rawValue: 1632)
        static let withInternetDateTime = Options(rawValue: 1907)
    }
    var formatOptions: Options = .withInternetDateTime
    var timeZone: TimeZone?

    override init() { super.init() }

    func string(from date: Date) -> String {
        if !formatOptions.contains(.withTime) { return _formatDate(date, "yyyy-MM-dd", "en_US") }
        return _isoDate(date, formatOptions.contains(.withFractionalSeconds))
    }
    func date(from string: String) -> Date? {
        _parseISO(string, true)
    }
    static func string(from date: Date, timeZone: Any, formatOptions: Options = .withInternetDateTime) -> String {
        _isoDate(date, formatOptions.contains(.withFractionalSeconds))
    }
}

class RelativeDateTimeFormatter: Formatter {
    enum DateTimeStyle { case numeric, named }
    enum UnitsStyle { case full, spellOut, short, abbreviated }

    var dateTimeStyle: DateTimeStyle = .numeric
    var unitsStyle: UnitsStyle = .full
    var locale: Locale?
    var calendar: Calendar?
    var formattingContext: Formatter.Context = .unknown

    override init() { super.init() }

    func localizedString(for date: Date, relativeTo reference: Date) -> String {
        _relativeTime(date, reference, dateTimeStyle == .named, "\(unitsStyle)")
    }
    func localizedString(fromTimeInterval interval: TimeInterval) -> String {
        _relativeTime(Date(timeIntervalSinceNow: interval), Date(), dateTimeStyle == .named, "\(unitsStyle)")
    }
    func localizedString(from components: DateComponents) -> String {
        let date = Calendar.current.date(byAdding: components, to: Date()) ?? Date()
        return localizedString(for: date, relativeTo: Date())
    }
    func string(for object: Any?) -> String? {
        object == nil ? nil : localizedString(for: object as! Date, relativeTo: Date())
    }
}

class ByteCountFormatter: Formatter {
    enum CountStyle { case file, memory, decimal, binary }
    struct Units: OptionSet {
        let rawValue: Int
        static let useBytes = Units(rawValue: 1)
        static let useKB = Units(rawValue: 2)
        static let useMB = Units(rawValue: 4)
        static let useGB = Units(rawValue: 8)
        static let useTB = Units(rawValue: 16)
        static let useAll = Units(rawValue: 65535)
    }
    var countStyle: CountStyle = .file
    var allowedUnits: Units = []
    var includesUnit = true
    var includesCount = true
    var includesActualByteCount = false
    var isAdaptive = true
    var zeroPadsFractionDigits = false
    var allowsNonnumericFormatting = true

    override init() { super.init() }

    func string(fromByteCount count: Int) -> String {
        _formatBytes(count, "\(countStyle)KB")
    }
    static func string(fromByteCount count: Int, countStyle: CountStyle) -> String {
        _formatBytes(count, "\(countStyle)KB")
    }
}

class ListFormatter: Formatter {
    var locale: Locale?
    var itemFormatter: Any?
    override init() { super.init() }
    func string(from items: [Any]) -> String? { _listText(items, "and") }
    static func localizedString(byJoining strings: [String]) -> String { _listText(strings, "and") }
}

class DateComponentsFormatter: Formatter {
    enum UnitsStyle { case positional, abbreviated, short, full, spellOut, brief }
    struct ZeroFormattingBehavior: OptionSet {
        let rawValue: Int
        static let `default` = ZeroFormattingBehavior(rawValue: 1)
        static let dropLeading = ZeroFormattingBehavior(rawValue: 2)
        static let dropMiddle = ZeroFormattingBehavior(rawValue: 4)
        static let dropTrailing = ZeroFormattingBehavior(rawValue: 8)
        static let dropAll = ZeroFormattingBehavior(rawValue: 14)
        static let pad = ZeroFormattingBehavior(rawValue: 65536)
    }
    var unitsStyle: UnitsStyle = .positional
    var allowedUnits: Any = []
    var zeroFormattingBehavior: ZeroFormattingBehavior = .default
    var maximumUnitCount = 0
    var calendar: Calendar?
    var allowsFractionalUnits = false
    var collapsesLargestUnit = false
    var includesApproximationPhrase = false
    var includesTimeRemainingPhrase = false
    var formattingContext: Formatter.Context = .unknown

    override init() { super.init() }

    func string(from interval: TimeInterval) -> String? {
        let names = ["year", "month", "weekOfMonth", "day", "hour", "minute", "second"]
        let sizes = [31536000, 2592000, 604800, 86400, 3600, 60, 1]
        let asked = ("\(allowedUnits)")
        let none = !names.contains { asked.contains($0) }
        var rest = Int(abs(interval).rounded())
        var parts: [(String, Int)] = []
        for i in 0..<names.count {
            if none ? i >= 3 : asked.contains(names[i]) {
                parts.append((names[i], rest / sizes[i]))
                rest = rest % sizes[i]
            }
        }
        let text = _join(parts)
        return interval < 0 ? "-" + text : text
    }
    func _join(_ all: [(String, Int)]) -> String {
        var parts = all
        if unitsStyle == .positional {
            let pads = zeroFormattingBehavior.contains(.pad)
            while !pads && parts.count > 1 && parts[0].1 == 0 { parts.removeFirst() }
            if parts.count == 1 { return "\(parts[0].1)" }
            var text = pads ? String(format: "%02d", parts[0].1) : "\(parts[0].1)"
            for part in parts.dropFirst() { text += ":" + String(format: "%02d", part.1) }
            return text
        }
        let some = parts.filter { $0.1 != 0 }
        parts = some.isEmpty ? Array(parts.suffix(1)) : some
        if maximumUnitCount > 0 { parts = Array(parts.prefix(maximumUnitCount)) }
        let words = parts.map { _unit($0.0, $0.1) }
        if unitsStyle == .abbreviated { return words.joined(separator: " ") }
        if unitsStyle == .brief { return words.joined(separator: " ") }
        return words.joined(separator: ", ")
    }
    func _unit(_ name: String, _ n: Int) -> String {
        let word = name == "weekOfMonth" ? "week" : name
        switch unitsStyle {
        case .abbreviated:
            return "\(n)" + (name == "month" ? "mo" : String(word.prefix(1)))
        case .brief, .short:
            let gap = unitsStyle == .brief ? "" : " "
            switch word {
            case "hour": return "\(n)\(gap)hr"
            case "minute": return "\(n)\(gap)min"
            case "second": return "\(n)\(gap)sec"
            case "month": return "\(n)\(gap)mo" + (n == 1 ? "" : "s")
            case "week": return "\(n)\(gap)wk" + (n == 1 ? "" : "s")
            case "year": return "\(n)\(gap)yr" + (n == 1 ? "" : "s")
            default: return "\(n)\(gap)day" + (n == 1 ? "" : "s")
            }
        case .spellOut:
            return "\(_spellOut(n)) \(word)" + (n == 1 ? "" : "s")
        default:
            return "\(n) \(word)" + (n == 1 ? "" : "s")
        }
    }
    func string(from start: Date, to end: Date) -> String? {
        string(from: end.timeIntervalSince(start))
    }
    func string(from components: DateComponents) -> String? {
        let end = Calendar.current.date(byAdding: components, to: Date(timeIntervalSinceReferenceDate: 0))
        return string(from: end?.timeIntervalSinceReferenceDate ?? 0)
    }
    static func localizedString(from components: DateComponents, unitsStyle: UnitsStyle) -> String? {
        let formatter = DateComponentsFormatter()
        formatter.unitsStyle = unitsStyle
        return formatter.string(from: components)
    }
}

class DateIntervalFormatter: Formatter {
    enum Style { case none, short, medium, long, full }
    var dateStyle: Style = .none
    var timeStyle: Style = .none
    var dateTemplate: String?
    var locale: Locale?
    var calendar: Calendar?
    var timeZone: TimeZone?
    override init() { super.init() }
    func string(from start: Date, to end: Date) -> String {
        let id = _localeID(locale)
        let sameDay = Calendar.current.isDate(start, inSameDayAs: end)
        let first = _formatDateStyles(start, "\(dateStyle)", "\(timeStyle)", id)
        if sameDay && timeStyle == .none { return first }
        return first + " – " + _formatDateStyles(end, sameDay ? "none" : "\(dateStyle)", "\(timeStyle)", id)
    }
}

struct DateInterval: Hashable {
    var start: Date
    var end: Date
    init(start: Date, end: Date) {
        self.start = start
        self.end = end
    }
    init(start: Date, duration: TimeInterval) {
        self.start = start
        self.end = start.addingTimeInterval(duration)
    }
    init() {
        start = Date()
        end = start
    }
    var duration: TimeInterval { end.timeIntervalSince(start) }
    func contains(_ date: Date) -> Bool { date >= start && date <= end }
    func intersects(_ other: DateInterval) -> Bool { start <= other.end && other.start <= end }
}

// Format styles kept in a property (`Decimal.FormatStyle.Currency(code: "USD")`).

typealias FloatingPointFormatStyle = NumberFormatStyle
typealias IntegerFormatStyle = NumberFormatStyle
extension Decimal { typealias FormatStyle = NumberFormatStyle }
extension Date { typealias FormatStyle = DateFormatStyle }

extension FormatStyle {
    func format(_ value: Any) -> String { value.formatted(self) }
}

extension CharacterSet {
    func contains(_ member: Any) -> Bool { "\(member)".trimmingCharacters(in: self).isEmpty }
    mutating func formUnion(_ other: CharacterSet) { self = union(other) }
    mutating func insert(charactersIn text: String) { self = union(CharacterSet(charactersIn: text)) }
    mutating func remove(charactersIn text: String) { self = subtracting(CharacterSet(charactersIn: text)) }
    mutating func invert() { self = inverted }
}

/// Reads numbers and words from the start of a string.
class Scanner {
    let string: String
    var charactersToBeSkipped: CharacterSet? = .whitespacesAndNewlines
    var caseSensitive = false
    private var characters: [Character]
    private var position = 0

    init(string: String) {
        self.string = string
        self.characters = Array(string)
    }

    var isAtEnd: Bool {
        skip()
        return position >= characters.count
    }
    var currentIndex: String.Index {
        get { string.index(string.startIndex, offsetBy: position) }
        set { position = string.distance(from: string.startIndex, to: newValue) }
    }
    var scanLocation: Int {
        get { position }
        set { position = newValue }
    }

    private func skip() {
        guard let skipped = charactersToBeSkipped else { return }
        while position < characters.count && skipped.contains(characters[position]) { position += 1 }
    }
    private func take(while test: (Character) -> Bool) -> String? {
        let start = position
        while position < characters.count && test(characters[position]) { position += 1 }
        return position > start ? String(characters[start..<position]) : nil
    }
    private func hexDigits() -> String? {
        skip()
        if position + 1 < characters.count && characters[position] == "0"
            && (characters[position + 1] == "x" || characters[position + 1] == "X") {
            position += 2
        }
        return take(while: { $0.isHexDigit })
    }

    func scanHexInt64(_ result: inout UInt64) -> Bool {
        guard let digits = hexDigits(), let value = UInt64(digits, radix: 16) else { return false }
        result = value
        return true
    }
    func scanHexInt32(_ result: inout UInt32) -> Bool {
        guard let digits = hexDigits(), let value = UInt32(digits, radix: 16) else { return false }
        result = value
        return true
    }
    func scanUInt64(representation: Any) -> UInt64? {
        guard let digits = hexDigits() else { return nil }
        return UInt64(digits, radix: 16)
    }
    func scanInt() -> Int? {
        skip()
        let start = position
        if position < characters.count && "+-".contains(characters[position]) { position += 1 }
        guard take(while: { $0.isNumber }) != nil else {
            position = start
            return nil
        }
        return Int(String(characters[start..<position]))
    }
    func scanDouble() -> Double? {
        skip()
        let start = position
        if position < characters.count && "+-".contains(characters[position]) { position += 1 }
        let whole = take(while: { $0.isNumber })
        var fraction: String? = nil
        if position < characters.count && characters[position] == "." {
            position += 1
            fraction = take(while: { $0.isNumber })
        }
        guard whole != nil || fraction != nil else {
            position = start
            return nil
        }
        return Double((whole ?? "0") + "." + (fraction ?? "0"))
    }
    func scanDecimal() -> Decimal? {
        guard let number = scanDouble() else { return nil }
        return Decimal(number)
    }
    func scanCharacter() -> Character? {
        skip()
        guard position < characters.count else { return nil }
        position += 1
        return characters[position - 1]
    }
    func scanString(_ text: String) -> String? {
        skip()
        let end = position + text.count
        guard end <= characters.count, String(characters[position..<end]) == text else { return nil }
        position = end
        return text
    }
    func scanCharacters(from set: CharacterSet) -> String? {
        skip()
        return take(while: { set.contains($0) })
    }
    func scanUpToCharacters(from set: CharacterSet) -> String? {
        skip()
        return take(while: { !set.contains($0) })
    }
    func scanUpToString(_ text: String) -> String? {
        skip()
        let start = position
        while position + text.count <= characters.count {
            if String(characters[position..<(position + text.count)]) == text {
                return position > start ? String(characters[start..<position]) : nil
            }
            position += 1
        }
        position = characters.count
        return position > start ? String(characters[start..<position]) : nil
    }
}
