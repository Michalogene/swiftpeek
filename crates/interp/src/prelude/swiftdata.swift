// SwiftData in memory (ADR-0031). A container holds the models inserted in it; a fetch finds
// them and the models they refer to. Nothing is written to a file: a preview starts empty.

protocol PersistentModel {}
protocol VersionedSchema {}
protocol SchemaMigrationPlan {}

struct PersistentIdentifier: Hashable {
    var entityName: String
    var _id: Int
}

struct Schema {
    var _types: [Any] = []
    init(_ types: [Any] = [], version: Any? = nil) { _types = types }
    init(versionedSchema: Any) { _types = versionedSchema.models }
    struct Version: Hashable {
        var major: Int, minor: Int, patch: Int
        init(_ major: Int, _ minor: Int, _ patch: Int) {
            self.major = major
            self.minor = minor
            self.patch = patch
        }
    }
}

enum MigrationStage {
    case lightweight(fromVersion: Any, toVersion: Any)
    case custom(fromVersion: Any, toVersion: Any, willMigrate: Any?, didMigrate: Any?)
}

struct ModelConfiguration {
    struct CloudKitDatabase {
        static let automatic = CloudKitDatabase()
        static let none = CloudKitDatabase()
        static func `private`(_ name: String) -> CloudKitDatabase { CloudKitDatabase() }
    }
    struct GroupContainer {
        static let automatic = GroupContainer()
        static let none = GroupContainer()
        static func identifier(_ name: String) -> GroupContainer { GroupContainer() }
    }
    var name: String
    var schema: Schema?
    var isStoredInMemoryOnly: Bool
    var allowsSave: Bool
    var url = URL(fileURLWithPath: "/dev/null")
    init(_ name: String? = nil, schema: Schema? = nil, isStoredInMemoryOnly: Bool = false, allowsSave: Bool = true, groupContainer: GroupContainer = .automatic, cloudKitDatabase: CloudKitDatabase = .automatic) {
        self.name = name ?? "default"
        self.schema = schema
        self.isStoredInMemoryOnly = isStoredInMemoryOnly
        self.allowsSave = allowsSave
    }
    init(_ name: String? = nil, schema: Schema? = nil, url: URL, allowsSave: Bool = true, cloudKitDatabase: CloudKitDatabase = .automatic) {
        self.init(name, schema: schema, isStoredInMemoryOnly: false, allowsSave: allowsSave)
        self.url = url
    }
    init(for types: Any..., isStoredInMemoryOnly: Bool = false) {
        self.init(nil, schema: Schema(types), isStoredInMemoryOnly: isStoredInMemoryOnly)
    }
}

final class ModelContainer {
    static let _fallback = ModelContainer(for: Schema())
    var schema: Schema
    var configurations: [ModelConfiguration]
    var _models: [Any] = []
    var _saved: [Any] = []
    lazy var mainContext = ModelContext(self)
    init(for types: Any..., migrationPlan: Any? = nil, configurations: ModelConfiguration...) throws {
        let first = types.first
        schema = first is Schema ? first : Schema(first is [Any] ? first : types)
        self.configurations = configurations
    }
    init(for types: Any..., migrationPlan: Any? = nil, configurations: [ModelConfiguration]) throws {
        let first = types.first
        schema = first is Schema ? first : Schema(first is [Any] ? first : types)
        self.configurations = configurations
    }
    func _ready(_ onSetup: (Any) -> Void) { onSetup(Result.success(self)) }
    func deleteAllData() { _models = [] }
    func erase() throws { _models = [] }
}

final class ModelContext {
    var container: ModelContainer
    var autosaveEnabled = true
    var undoManager: Any?
    var author: String?
    var hasChanges = false
    init(_ container: ModelContainer) { self.container = container }

    func insert(_ model: Any) {
        hasChanges = true
        if !container._models.contains(where: { $0 === model }) { container._models.append(model) }
        _ = _modelsOf(container._models, nil, self)
    }
    func delete(_ model: Any) {
        hasChanges = true
        container._models = _modelsWithout(container._models, model)
    }
    func delete(model: Any, where predicate: Predicate? = nil, includeSubclasses: Bool = true) throws {
        for found in _modelsOf(container._models, model, self) where predicate == nil || predicate!.evaluate(found) { delete(found) }
    }
    func save() throws {
        hasChanges = false
        container._saved = _modelsOf(container._models, nil, self)
    }
    func rollback() {
        hasChanges = false
        container._models = container._saved
    }
    func reset() {}
    func processPendingChanges() {}
    func transaction(block: () throws -> Void) throws {
        try block()
        try save()
    }

    func fetch(_ descriptor: FetchDescriptor) throws -> [Any] { _fetch(descriptor, descriptor._element) }
    func fetch(_ descriptor: FetchDescriptor, batchSize: Int) throws -> [Any] { _fetch(descriptor, descriptor._element) }
    func fetchCount(_ descriptor: FetchDescriptor) throws -> Int { _fetch(descriptor, descriptor._element).count }
    func fetchIdentifiers(_ descriptor: FetchDescriptor) throws -> [Any] { _fetch(descriptor, descriptor._element).map { $0.persistentModelID } }
    func enumerate(_ descriptor: FetchDescriptor, batchSize: Int = 5000, allowEscapingMutations: Bool = false, block: (Any) throws -> Void) throws {
        for model in _fetch(descriptor, descriptor._element) { try block(model) }
    }
    func model(for id: Any) -> Any { registeredModel(for: id) }
    func registeredModel(for id: Any) -> Any? {
        _modelsOf(container._models, nil, self).first { $0.persistentModelID == id }
    }
    func _fetch(_ descriptor: Any, _ type: Any?) -> [Any] {
        var found = type == nil ? [] : _modelsOf(container._models, type, self)
        if let predicate = descriptor.predicate { found = found.filter { predicate.evaluate($0) } }
        found = _sortedBy(found, descriptor.sortBy)
        if let offset = descriptor.fetchOffset { found = Array(found.dropFirst(offset)) }
        if let limit = descriptor.fetchLimit, limit > 0 { found = Array(found.prefix(limit)) }
        return found
    }
}

struct FetchDescriptor<T> {
    var predicate: Predicate?
    var sortBy: [SortDescriptor]
    var fetchLimit: Int?
    var fetchOffset: Int?
    var includePendingChanges = true
    var propertiesToFetch: [Any] = []
    var relationshipKeyPathsForPrefetching: [Any] = []
    var _type: Any?
    init(predicate: Predicate? = nil, sortBy: [SortDescriptor] = []) {
        self.predicate = predicate
        self.sortBy = sortBy
    }
    var _element: Any? { _type ?? predicate?._type ?? sortBy.first?._type }
}

struct Predicate<Input> {
    var _body: (Any) -> Bool
    var _type: Any?
    init(_ body: @escaping (Any) -> Bool) { _body = body }
    func evaluate(_ value: Any) throws -> Bool { _body(value) }
    static var `true`: Predicate { Predicate { _ in true } }
    static var `false`: Predicate { Predicate { _ in false } }
}

enum SortOrder { case forward, reverse }

struct SortDescriptor<Compared> {
    enum StringComparator { case lexical, localized, localizedStandard }
    var keyPath: Any
    var order: SortOrder
    var _type: Any?
    var _comparator: Any?
    init(_ keyPath: Any, comparator: StringComparator = .localizedStandard, order: SortOrder = .forward) {
        self.keyPath = keyPath
        self.order = order
        _type = _rootType(keyPath)
        _comparator = comparator
    }
}

struct KeyPathComparator<Compared> {
    var keyPath: Any
    var order: SortOrder
    var _comparator: Any?
    init(_ keyPath: Any, comparator: Any? = nil, order: SortOrder = .forward) {
        self.keyPath = keyPath
        self.order = order
    }
}

struct Query {
    var _descriptor: FetchDescriptor
    var _results: Any = []
    var _context: Any?
    var wrappedValue: Any { _results }
    var modelContext: Any? { _context }
    var fetchError: Any? { nil }
    init(_ descriptor: FetchDescriptor, animation: Any? = nil, transaction: Any? = nil) { _descriptor = descriptor }
    init(filter: Predicate? = nil, sort descriptors: [SortDescriptor] = [], animation: Any? = nil, transaction: Any? = nil) {
        _descriptor = FetchDescriptor(predicate: filter, sortBy: descriptors)
    }
    init(filter: Predicate? = nil, sort keyPath: KeyPath, order: SortOrder = .forward, animation: Any? = nil, transaction: Any? = nil) {
        _descriptor = FetchDescriptor(predicate: filter, sortBy: [SortDescriptor(keyPath, order: order)])
    }
    func _run(_ context: Any, _ type: Any?) -> Query {
        var query = self
        query._context = context
        query._results = context._fetch(_descriptor, type ?? _descriptor._element)
        return query
    }
}
