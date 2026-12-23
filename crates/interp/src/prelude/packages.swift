// Two packages so common that previews of real projects need them: what they compute is small
// and does not depend on the device. A type of the project with the same name replaces these.

// SFSafeSymbols: `Image(systemSymbol: .houseFill)`. The interpreter makes the static members
// from their names.

struct SFSymbol: Hashable {
    var rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
}

// swift-dependencies: `@Dependency(\.environment) var environment`. Previews see `previewValue`,
// which is `liveValue` unless the key says otherwise.

protocol TestDependencyKey {}
protocol DependencyKey: TestDependencyKey {}

extension DependencyKey {
    static var testValue: Any { liveValue }
    static var previewValue: Any { liveValue }
}

struct DependencyValues {
    var _values: [AnyHashable: Any] = [:]
    static var _current = DependencyValues()
    init() {}
    subscript(key: Any) -> Any {
        get {
            if let set = _values[_keyName(key)] { return set[0] }
            return key.previewValue
        }
        set { _values[_keyName(key)] = [newValue] }
    }
}

@propertyWrapper struct Dependency {
    var _path: Any
    init(_ path: Any) { _path = path }
    var wrappedValue: Any { DependencyValues._current[keyPath: _path] }
}

func withDependencies(_ update: (inout DependencyValues) -> Void, operation: () -> Any) -> Any {
    let old = DependencyValues._current
    update(&DependencyValues._current)
    let result = operation()
    DependencyValues._current = old
    return result
}
