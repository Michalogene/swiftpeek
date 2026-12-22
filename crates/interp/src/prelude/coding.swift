// `Codable` (ADR-0030): the coders and their containers. What the compiler synthesizes and the
// JSON text are in `codable.rs` and `json.rs`; names that start with `_` call them.

protocol CodingKey {}

extension CodingKey {
    var stringValue: String { _codingKeyString(self) }
    var intValue: Int? { _codingKeyInt(self) }
    var description: String { _codingKeyString(self) }
}

struct _AnyKey: CodingKey {
    var stringValue: String
    var intValue: Int?
    init(stringValue: String, intValue: Int? = nil) {
        self.stringValue = stringValue
        self.intValue = intValue
    }
    var description: String { stringValue }
}

enum DecodingError: Error {
    struct Context {
        var codingPath: [Any]
        var debugDescription: String
        var underlyingError: Any?
        init(codingPath: [Any], debugDescription: String, underlyingError: Any? = nil) {
            self.codingPath = codingPath
            self.debugDescription = debugDescription
            self.underlyingError = underlyingError
        }
    }
    case typeMismatch(Any, Context)
    case valueNotFound(Any, Context)
    case keyNotFound(Any, Context)
    case dataCorrupted(Context)

    var errorDescription: String? {
        switch self {
        case .keyNotFound, .valueNotFound: return "The data couldn’t be read because it is missing."
        default: return "The data couldn’t be read because it isn’t in the correct format."
        }
    }
    static func dataCorruptedError(in container: Any, debugDescription: String) -> DecodingError {
        .dataCorrupted(Context(codingPath: container.codingPath, debugDescription: debugDescription))
    }
    static func dataCorruptedError(forKey key: Any, in container: Any, debugDescription: String) -> DecodingError {
        .dataCorrupted(Context(codingPath: container.codingPath + [key], debugDescription: debugDescription))
    }
}

enum EncodingError: Error {
    struct Context {
        var codingPath: [Any]
        var debugDescription: String
        var underlyingError: Any?
        init(codingPath: [Any], debugDescription: String, underlyingError: Any? = nil) {
            self.codingPath = codingPath
            self.debugDescription = debugDescription
            self.underlyingError = underlyingError
        }
    }
    case invalidValue(Any, Context)
}

func _decodingFailure(_ kind: String, _ type: Any, _ key: Any?, _ path: [Any], _ text: String) -> DecodingError {
    let context = DecodingError.Context(codingPath: path, debugDescription: text)
    switch kind {
    case "typeMismatch": return DecodingError.typeMismatch(type, context)
    case "valueNotFound": return DecodingError.valueNotFound(type, context)
    case "keyNotFound": return DecodingError.keyNotFound(key, context)
    default: return DecodingError.dataCorrupted(context)
    }
}

func _encodingFailure(_ value: Any, _ path: [Any]) -> EncodingError {
    EncodingError.invalidValue(value, EncodingError.Context(
        codingPath: path,
        debugDescription: "Unable to encode \(value) directly in JSON."
    ))
}

class JSONDecoder {
    enum KeyDecodingStrategy {
        case useDefaultKeys
        case convertFromSnakeCase
        case custom(([Any]) -> Any)
    }
    enum DateDecodingStrategy {
        case deferredToDate
        case secondsSince1970
        case millisecondsSince1970
        case iso8601
        case formatted(Any)
        case custom((Any) throws -> Date)
    }
    enum DataDecodingStrategy {
        case deferredToData
        case base64
        case custom((Any) throws -> Data)
    }
    enum NonConformingFloatDecodingStrategy {
        case `throw`
        case convertFromString(positiveInfinity: String, negativeInfinity: String, nan: String)
    }
    var keyDecodingStrategy: KeyDecodingStrategy = .useDefaultKeys
    var dateDecodingStrategy: DateDecodingStrategy = .deferredToDate
    var dataDecodingStrategy: DataDecodingStrategy = .base64
    var nonConformingFloatDecodingStrategy: NonConformingFloatDecodingStrategy = .throw
    var userInfo: [AnyHashable: Any] = [:]
    var allowsJSON5 = false
    var assumesTopLevelDictionary = false

    init() {}

    func decode(_ type: Any, from data: Any) throws -> Any {
        try _decodeNode(type, _jsonParse(data), [], self)
    }
}

class JSONEncoder {
    struct OutputFormatting: OptionSet {
        let rawValue: Int
        static let prettyPrinted = OutputFormatting(rawValue: 1)
        static let sortedKeys = OutputFormatting(rawValue: 2)
        static let withoutEscapingSlashes = OutputFormatting(rawValue: 8)
    }
    enum KeyEncodingStrategy {
        case useDefaultKeys
        case convertToSnakeCase
        case custom(([Any]) -> Any)
    }
    enum DateEncodingStrategy {
        case deferredToDate
        case secondsSince1970
        case millisecondsSince1970
        case iso8601
        case formatted(Any)
        case custom((Date, Any) throws -> Void)
    }
    enum DataEncodingStrategy {
        case deferredToData
        case base64
        case custom((Data, Any) throws -> Void)
    }
    var outputFormatting: OutputFormatting = []
    var keyEncodingStrategy: KeyEncodingStrategy = .useDefaultKeys
    var dateEncodingStrategy: DateEncodingStrategy = .deferredToDate
    var dataEncodingStrategy: DataEncodingStrategy = .base64
    var userInfo: [AnyHashable: Any] = [:]

    init() {}

    func encode(_ value: Any) throws -> Data {
        var layout: [String] = []
        if outputFormatting.contains(.prettyPrinted) { layout.append("prettyPrinted") }
        if outputFormatting.contains(.sortedKeys) { layout.append("sortedKeys") }
        if outputFormatting.contains(.withoutEscapingSlashes) { layout.append("withoutEscapingSlashes") }
        return _jsonWrite(try _encodeNode(value, [], self), layout)
    }
}

// Property lists keep their values as JSON here: what one writes, the other reads.
class PropertyListDecoder {
    var userInfo: [AnyHashable: Any] = [:]
    init() {}
    func decode(_ type: Any, from data: Any) throws -> Any {
        try _decodeNode(type, _plistParse(data), [], self)
    }
}

class PropertyListEncoder {
    enum OutputFormat { case binary, xml, openStep }
    var outputFormat: OutputFormat = .binary
    var userInfo: [AnyHashable: Any] = [:]
    init() {}
    func encode(_ value: Any) throws -> Data {
        _jsonWrite(try _encodeNode(value, [], self), [])
    }
}

class JSONSerialization {
    struct ReadingOptions: OptionSet {
        let rawValue: Int
        static let mutableContainers = ReadingOptions(rawValue: 1)
        static let mutableLeaves = ReadingOptions(rawValue: 2)
        static let allowFragments = ReadingOptions(rawValue: 4)
        static let fragmentsAllowed = ReadingOptions(rawValue: 4)
    }
    struct WritingOptions: OptionSet {
        let rawValue: Int
        static let prettyPrinted = WritingOptions(rawValue: 1)
        static let sortedKeys = WritingOptions(rawValue: 2)
        static let fragmentsAllowed = WritingOptions(rawValue: 4)
        static let withoutEscapingSlashes = WritingOptions(rawValue: 8)
    }
    static func jsonObject(with data: Any, options: ReadingOptions = []) throws -> Any {
        _jsonObject(try _jsonParse(data), NSNull._shared)
    }
    static func data(withJSONObject object: Any, options: WritingOptions = []) throws -> Data {
        var layout: [String] = []
        if options.contains(.prettyPrinted) { layout.append("prettyPrinted") }
        if options.contains(.sortedKeys) { layout.append("sortedKeys") }
        return _jsonWrite(try _encodeNode(object, [], nil), layout)
    }
    static func isValidJSONObject(_ object: Any) -> Bool { true }
}

// Decoding containers.

protocol Decoder {}
protocol Encoder {}

struct _TreeDecoder: Decoder {
    var node: Any
    var codingPath: [Any]
    var options: Any
    var userInfo: [AnyHashable: Any] { options?.userInfo ?? [:] }

    func container(keyedBy type: Any) throws -> Any {
        KeyedDecodingContainer(
            node: try _decodeKeyed(node, codingPath, options), codingPath: codingPath, options: options, keyType: type
        )
    }
    func unkeyedContainer() throws -> Any {
        UnkeyedDecodingContainer(
            items: try _decodeNode([Any].self, node, codingPath, options), codingPath: codingPath, options: options
        )
    }
    func singleValueContainer() throws -> Any {
        SingleValueDecodingContainer(node: node, codingPath: codingPath, options: options)
    }
}

struct KeyedDecodingContainer {
    var node: Any
    var codingPath: [Any]
    var options: Any
    var keyType: Any

    var allKeys: [Any] {
        node.keys.compactMap { _codingKeyNamed(keyType, $0) }
    }
    func contains(_ key: Any) -> Bool {
        node.keys.contains(_codingKeyString(key))
    }
    func decode(_ type: Any, forKey key: Any) throws -> Any {
        try _decodeMember(type, node, key, codingPath, options, false)
    }
    func decodeIfPresent(_ type: Any, forKey key: Any) throws -> Any? {
        try _decodeMember(type, node, key, codingPath, options, true)
    }
    func decodeNil(forKey key: Any) throws -> Bool {
        node[_codingKeyString(key)] == nil
    }
    func nestedContainer(keyedBy type: Any, forKey key: Any) throws -> Any {
        try _nested(key).container(keyedBy: type)
    }
    func nestedUnkeyedContainer(forKey key: Any) throws -> Any {
        try _nested(key).unkeyedContainer()
    }
    func superDecoder() throws -> Any {
        _TreeDecoder(node: node["super"], codingPath: codingPath, options: options)
    }
    func superDecoder(forKey key: Any) throws -> Any {
        try _nested(key)
    }
    func _nested(_ key: Any) throws -> Any {
        let inner = try _decodeMember(Any.self, node, key, codingPath, options, false)
        return _TreeDecoder(node: inner, codingPath: codingPath + [key], options: options)
    }
}

struct UnkeyedDecodingContainer {
    var items: [Any]
    var codingPath: [Any]
    var options: Any
    var currentIndex: Int = 0

    var count: Int? { items.count }
    var isAtEnd: Bool { currentIndex >= items.count }

    mutating func _next(_ type: Any) throws -> Any? {
        if currentIndex >= items.count {
            throw _decodingFailure("valueNotFound", type, nil, codingPath, "Unkeyed container is at end.")
        }
        currentIndex += 1
        return items[currentIndex - 1]
    }
    mutating func decode(_ type: Any) throws -> Any {
        let node = try _next(type)
        return try _decodeNode(type, node, codingPath + [currentIndex - 1], options)
    }
    mutating func decodeIfPresent(_ type: Any) throws -> Any? {
        if isAtEnd { return nil }
        let node = try _next(type)
        if node == nil { return nil }
        return try _decodeNode(type, node, codingPath + [currentIndex - 1], options)
    }
    mutating func decodeNil() throws -> Bool {
        if isAtEnd { return true }
        if items[currentIndex] == nil {
            currentIndex += 1
            return true
        }
        return false
    }
    mutating func _decoder() throws -> Any {
        let node = try _next(Any.self)
        return _TreeDecoder(node: node, codingPath: codingPath + [currentIndex - 1], options: options)
    }
    mutating func nestedContainer(keyedBy type: Any) throws -> Any {
        try _decoder().container(keyedBy: type)
    }
    mutating func nestedUnkeyedContainer() throws -> Any {
        try _decoder().unkeyedContainer()
    }
    mutating func superDecoder() throws -> Any {
        try _decoder()
    }
}

struct SingleValueDecodingContainer {
    var node: Any
    var codingPath: [Any]
    var options: Any

    func decodeNil() -> Bool { node == nil }
    func decode(_ type: Any) throws -> Any {
        try _decodeNode(type, node, codingPath, options)
    }
}

// Encoding containers: `_EncodingBox` is the JSON tree being written, shared by the containers.

class _EncodingBox {
    var kind: String
    var keys: [Any] = []
    var values: [Any] = []
    init(_ kind: String) { self.kind = kind }
    func put(_ key: Any, _ value: Any) {
        if let i = keys.firstIndex(of: key) {
            values[i] = value
        } else {
            keys.append(key)
            values.append(value)
        }
    }
}

class _TreeEncoder: Encoder {
    var codingPath: [Any]
    var options: Any
    var box = _EncodingBox("value")
    init(codingPath: [Any], options: Any) {
        self.codingPath = codingPath
        self.options = options
    }
    var userInfo: [AnyHashable: Any] { options?.userInfo ?? [:] }

    func container(keyedBy type: Any) -> Any {
        if box.kind != "object" { box.kind = "object" }
        return KeyedEncodingContainer(box: box, codingPath: codingPath, options: options, keyType: type)
    }
    func unkeyedContainer() -> Any {
        if box.kind != "array" { box.kind = "array" }
        return UnkeyedEncodingContainer(box: box, codingPath: codingPath, options: options)
    }
    func singleValueContainer() -> Any {
        SingleValueEncodingContainer(box: box, codingPath: codingPath, options: options)
    }
    // A synthesized encoding writes its whole tree; an object joins the keys already there.
    func _fill(_ tree: Any) {
        if let object = tree as? [String: Any] {
            box.kind = "object"
            for (key, value) in object { box.put(key, value) }
        } else {
            box.kind = "value"
            box.values = [tree]
        }
    }
}

struct KeyedEncodingContainer {
    var box: Any
    var codingPath: [Any]
    var options: Any
    var keyType: Any

    func encode(_ value: Any, forKey key: Any) throws {
        box.put(_encodeKey(key, codingPath, options), try _encodeNode(value, codingPath + [key], options))
    }
    func encodeIfPresent(_ value: Any?, forKey key: Any) throws {
        if value != nil { try encode(value, forKey: key) }
    }
    func encodeNil(forKey key: Any) throws {
        box.put(_encodeKey(key, codingPath, options), nil)
    }
    func _inner(_ key: Any) -> Any {
        let encoder = _TreeEncoder(codingPath: codingPath + [key], options: options)
        box.put(_encodeKey(key, codingPath, options), encoder.box)
        return encoder
    }
    func nestedContainer(keyedBy type: Any, forKey key: Any) -> Any {
        _inner(key).container(keyedBy: type)
    }
    func nestedUnkeyedContainer(forKey key: Any) -> Any {
        _inner(key).unkeyedContainer()
    }
    func superEncoder() -> Any {
        _inner("super")
    }
    func superEncoder(forKey key: Any) -> Any {
        _inner(key)
    }
}

struct UnkeyedEncodingContainer {
    var box: Any
    var codingPath: [Any]
    var options: Any
    var count: Int { box.values.count }

    func encode(_ value: Any) throws {
        box.values.append(try _encodeNode(value, codingPath + [box.values.count], options))
    }
    func encode(contentsOf values: Any) throws {
        for value in values { try encode(value) }
    }
    func encodeNil() throws {
        box.values.append(nil)
    }
    func _inner() -> Any {
        let encoder = _TreeEncoder(codingPath: codingPath + [box.values.count], options: options)
        box.values.append(encoder.box)
        return encoder
    }
    func nestedContainer(keyedBy type: Any) -> Any { _inner().container(keyedBy: type) }
    func nestedUnkeyedContainer() -> Any { _inner().unkeyedContainer() }
    func superEncoder() -> Any { _inner() }
}

struct SingleValueEncodingContainer {
    var box: Any
    var codingPath: [Any]
    var options: Any

    func encode(_ value: Any) throws {
        box.values = [try _encodeNode(value, codingPath, options)]
    }
    func encodeNil() throws {
        box.values = [nil]
    }
}
