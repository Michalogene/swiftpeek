// The environment of a view (ADR-0031): the keys of the project, and what `.environment(_:_:)`
// set. What the device says (`\.colorScheme`, `\.locale`…) is answered by the engine.

protocol EnvironmentKey {}

struct EnvironmentValues {
    var _values: [AnyHashable: Any] = [:]
    init() {}
    subscript(key: Any) -> Any {
        get {
            if let set = _values[_keyName(key)] { return set[0] }
            return key.defaultValue
        }
        set { _values[_keyName(key)] = [newValue] }
    }
    var modelContext: ModelContext {
        get {
            if let set = _values["modelContext"] { return set[0] }
            return ModelContainer._fallback.mainContext
        }
        set { _values["modelContext"] = [newValue] }
    }
}

struct PresentationMode {
    var isPresented: Bool
    var _dismiss: Any
    func dismiss() { _dismiss() }
}
