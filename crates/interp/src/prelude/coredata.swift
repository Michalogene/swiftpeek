// Core Data in memory (ADR-0033): objects of the classes the project declares, held by their
// context. Attributes without a value read as the zero of their type. Model files
// (`.xcdatamodeld`) are not read, so the classes Xcode generates from them stay unknown;
// predicate formats are not evaluated (every object matches).

let NSSQLiteStoreType = "SQLite"
let NSInMemoryStoreType = "InMemory"
let NSBinaryStoreType = "Binary"
let NSPersistentHistoryTrackingKey = "NSPersistentHistoryTrackingKey"
let NSPersistentStoreRemoteChangeNotificationPostOptionKey = "NSPersistentStoreRemoteChangeNotificationOptionKey"
let NSMigratePersistentStoresAutomaticallyOption = "NSMigratePersistentStoresAutomaticallyOption"
let NSInferMappingModelAutomaticallyOption = "NSInferMappingModelAutomaticallyOption"
let NSErrorMergePolicy = NSMergePolicy.error
let NSMergeByPropertyObjectTrumpMergePolicy = NSMergePolicy.mergeByPropertyObjectTrump
let NSMergeByPropertyStoreTrumpMergePolicy = NSMergePolicy.mergeByPropertyStoreTrump
let NSOverwriteMergePolicy = NSMergePolicy.overwrite
let NSRollbackMergePolicy = NSMergePolicy.rollback
let NSInsertedObjectsKey = "inserted"
let NSUpdatedObjectsKey = "updated"
let NSDeletedObjectsKey = "deleted"
let NSRefreshedObjectsKey = "refreshed"

class NSMergePolicy: NSObject {
    static let error = NSMergePolicy()
    static let mergeByPropertyObjectTrump = NSMergePolicy()
    static let mergeByPropertyStoreTrump = NSMergePolicy()
    static let overwrite = NSMergePolicy()
    static let rollback = NSMergePolicy()
}

enum NSManagedObjectContextConcurrencyType { case mainQueueConcurrencyType, privateQueueConcurrencyType }

enum NSAttributeType {
    case undefinedAttributeType, integer16AttributeType, integer32AttributeType, integer64AttributeType, decimalAttributeType, doubleAttributeType, floatAttributeType, stringAttributeType, booleanAttributeType, dateAttributeType, binaryDataAttributeType, UUIDAttributeType, URIAttributeType, transformableAttributeType, objectIDAttributeType, compositeAttributeType
}

enum NSDeleteRule { case noActionDeleteRule, nullifyDeleteRule, cascadeDeleteRule, denyDeleteRule }

class NSPropertyDescription: NSObject {
    var name = ""
    var isOptional = true
    var isTransient = false
}

class NSAttributeDescription: NSPropertyDescription {
    var attributeType: NSAttributeType = .undefinedAttributeType
    var defaultValue: Any?
    var valueTransformerName: String?
    var allowsExternalBinaryDataStorage = false
}

class NSRelationshipDescription: NSPropertyDescription {
    var destinationEntity: NSEntityDescription?
    var inverseRelationship: NSRelationshipDescription?
    var deleteRule: NSDeleteRule = .nullifyDeleteRule
    var minCount = 0
    var maxCount = 0
    var isOrdered = false
    var isToMany: Bool { maxCount != 1 }
}

class NSFetchIndexElementDescription: NSObject {
    init(property: NSPropertyDescription, collationType: Any? = nil) {}
}

class NSFetchIndexDescription: NSObject {
    init(name: String, elements: [NSFetchIndexElementDescription]?) {}
}

class NSEntityDescription: NSObject {
    var name: String?
    var managedObjectClassName = "NSManagedObject"
    var properties: [NSPropertyDescription] = []
    var indexes: [NSFetchIndexDescription] = []
    var uniquenessConstraints: [[Any]] = []
    var isAbstract = false
    var subentities: [NSEntityDescription] = []
    static func entity(forEntityName name: String, in context: NSManagedObjectContext) -> NSEntityDescription? {
        let entity = NSEntityDescription()
        entity.name = name
        return entity
    }
}

class NSManagedObjectModel: NSObject {
    var entities: [NSEntityDescription] = []
    var entitiesByName: [String: NSEntityDescription] {
        var found: [String: NSEntityDescription] = [:]
        for entity in entities { found[entity.name ?? ""] = entity }
        return found
    }
    override init() {}
    init?(contentsOf url: URL) {}
    static func mergedModel(from bundles: [Bundle]?) -> NSManagedObjectModel? { NSManagedObjectModel() }
}

struct NSManagedObjectID: Hashable {
    var _id: Int
    var isTemporaryID: Bool { false }
    func uriRepresentation() -> URL { URL(string: "x-coredata://store/p\(_id)")! }
}

@Model class NSManagedObject {
    var _context: NSManagedObjectContext?
    init(context: NSManagedObjectContext) { context.insert(self) }
    init(entity: NSEntityDescription, insertInto context: NSManagedObjectContext?) { context?.insert(self) }
    var managedObjectContext: NSManagedObjectContext? { _context }
    var isInserted: Bool { _context != nil }
    var isDeleted: Bool { false }
    var isFault: Bool { false }
    var hasChanges: Bool { false }
    static func description() -> String { String(describing: self) }
    static func entity() -> NSEntityDescription {
        let entity = NSEntityDescription()
        entity.name = String(describing: self)
        return entity
    }
    func awakeFromInsert() {}
    func awakeFromFetch() {}
    func willSave() {}
    func didSave() {}
}

class NSPersistentStoreDescription: NSObject {
    var type = NSSQLiteStoreType
    var url: URL?
    var isReadOnly = false
    var shouldAddStoreAsynchronously = false
    var shouldMigrateStoreAutomatically = true
    var shouldInferMappingModelAutomatically = true
    var cloudKitContainerOptions: Any?
    override init() {}
    init(url: URL) { self.url = url }
    func setOption(_ option: Any?, forKey key: String) {}
    func setValue(_ value: Any?, forPragmaNamed name: String) {}
}

class NSPersistentStore: NSObject {
    var url: URL?
}

class NSPersistentStoreCoordinator: NSObject {
    var persistentStores: [NSPersistentStore] = []
    var managedObjectModel = NSManagedObjectModel()
    override init() {}
    init(managedObjectModel model: NSManagedObjectModel) { managedObjectModel = model }
    func remove(_ store: NSPersistentStore) throws {}
    func destroyPersistentStore(at url: URL, type: Any, options: Any? = nil) throws {}
}

class NSPersistentContainer: NSObject {
    var name: String
    var managedObjectModel: NSManagedObjectModel
    var persistentStoreDescriptions = [NSPersistentStoreDescription()]
    var persistentStoreCoordinator = NSPersistentStoreCoordinator()
    let viewContext = NSManagedObjectContext()
    init(name: String) {
        self.name = name
        managedObjectModel = NSManagedObjectModel()
    }
    init(name: String, managedObjectModel model: NSManagedObjectModel) {
        self.name = name
        managedObjectModel = model
    }
    static func defaultDirectoryURL() -> URL { FileManager.default.temporaryDirectory }
    func loadPersistentStores(completionHandler block: (NSPersistentStoreDescription, Error?) -> Void) {
        for description in persistentStoreDescriptions { block(description, nil) }
    }
    // Every context sees the same objects: nothing is saved to a store and merged back.
    func newBackgroundContext() -> NSManagedObjectContext { viewContext }
    func performBackgroundTask(_ block: (NSManagedObjectContext) -> Void) { block(viewContext) }
}

class NSPersistentCloudKitContainer: NSPersistentContainer {}

class NSManagedObjectContext: NSObject {
    var parent: NSManagedObjectContext?
    var persistentStoreCoordinator: NSPersistentStoreCoordinator?
    var automaticallyMergesChangesFromParent = false
    var mergePolicy: Any?
    var name: String?
    var transactionAuthor: String?
    var undoManager: Any?
    var stalenessInterval: TimeInterval = -1
    var userInfo: [AnyHashable: Any] = [:]
    var hasChanges = false
    var _objects: [Any] = []
    var _saved: [Any] = []
    override init() {}
    init(concurrencyType type: NSManagedObjectContextConcurrencyType) {}
    init(_ type: NSManagedObjectContextConcurrencyType) {}
    var registeredObjects: [Any] { _objects }
    var insertedObjects: [Any] { [] }
    var updatedObjects: [Any] { [] }
    var deletedObjects: [Any] { [] }

    func insert(_ object: Any) {
        hasChanges = true
        object._context = self
        if !_objects.contains(where: { $0 === object }) { _objects.append(object) }
    }
    func delete(_ object: Any) {
        hasChanges = true
        _objects = _modelsWithout(_objects, object)
    }
    func save() throws {
        hasChanges = false
        _saved = _objects
    }
    func rollback() {
        hasChanges = false
        _objects = _saved
    }
    func reset() {}
    func refresh(_ object: Any, mergeChanges: Bool) {}
    func refreshAllObjects() {}
    func processPendingChanges() {}
    func obtainPermanentIDs(for objects: [Any]) throws {}
    func perform(_ block: () -> Void) { block() }
    func perform(schedule: Any? = nil, _ block: () throws -> Any) async rethrows -> Any { try block() }
    func performAndWait(_ block: () throws -> Any) rethrows -> Any { try block() }
    func fetch(_ request: NSFetchRequest) throws -> [Any] { _fetch(request, request._type) }
    func count(for request: NSFetchRequest) throws -> Int { _fetch(request, request._type).count }
    func execute(_ request: Any) throws -> Any? { nil }
    func _fetch(_ request: Any, _ type: Any?) -> [Any] {
        var found = type == nil ? _objects : _modelsOf(_objects, type, self)
        if type == nil, let name = request.entityName { found = found.filter { "\(Swift.type(of: $0))" == name } }
        if let predicate = request.predicate { found = found.filter { predicate.evaluate(with: $0) } }
        found = _sortedBy(found, request.sortDescriptors ?? [])
        if request.fetchOffset > 0 { found = Array(found.dropFirst(request.fetchOffset)) }
        if request.fetchLimit > 0 { found = Array(found.prefix(request.fetchLimit)) }
        return found
    }
}

enum NSFetchRequestResultType { case managedObjectResultType, managedObjectIDResultType, dictionaryResultType, countResultType }

protocol NSFetchRequestResult {}

class NSFetchRequest<ResultType>: NSObject {
    var entityName: String?
    var entity: NSEntityDescription?
    var predicate: Any?
    var sortDescriptors: [Any]?
    var fetchLimit = 0
    var fetchOffset = 0
    var fetchBatchSize = 0
    var resultType: NSFetchRequestResultType = .managedObjectResultType
    var returnsObjectsAsFaults = true
    var returnsDistinctResults = false
    var includesPendingChanges = true
    var includesSubentities = true
    var includesPropertyValues = true
    var propertiesToFetch: [Any]?
    var relationshipKeyPathsForPrefetching: [String]?
    var _type: Any?
    override init() {}
    init(entityName: String) { self.entityName = entityName }
}

class NSBatchDeleteRequest: NSObject {
    var resultType: Any?
    init(fetchRequest: Any) {}
    init(objectIDs: [Any]) {}
}

struct NSSortDescriptor {
    var keyPath: Any?
    var key: String?
    var ascending: Bool
    var order: SortOrder { ascending ? .forward : .reverse }
    init(key: String?, ascending: Bool, selector: Any? = nil) {
        self.key = key
        self.ascending = ascending
    }
    init(keyPath: Any, ascending: Bool) {
        self.keyPath = keyPath
        self.ascending = ascending
    }
    init(_ descriptor: SortDescriptor) {
        keyPath = descriptor.keyPath
        ascending = descriptor.order == .forward
    }
}

class NSCompoundPredicate: NSPredicate {
    var _parts: [NSPredicate]
    var _any: Bool
    init(_ parts: [NSPredicate], any: Bool) {
        _parts = parts
        _any = any
        super.init(value: true)
    }
    convenience init(andPredicateWithSubpredicates parts: [NSPredicate]) { self.init(parts, any: false) }
    convenience init(orPredicateWithSubpredicates parts: [NSPredicate]) { self.init(parts, any: true) }
    convenience init(notPredicateWithSubpredicate part: NSPredicate) { self.init([], any: false) }
    override func evaluate(with object: Any?) -> Bool {
        _any ? _parts.contains { $0.evaluate(with: object) } : _parts.allSatisfy { $0.evaluate(with: object) }
    }
}

protocol NSFetchedResultsControllerDelegate {}

struct NSFetchedResultsSectionInfo {
    var name: String
    var objects: [Any]?
    var numberOfObjects: Int { objects?.count ?? 0 }
    var indexTitle: String? { name.first.map { String($0) } }
}

class NSFetchedResultsController<ResultType>: NSObject {
    var fetchRequest: NSFetchRequest
    var managedObjectContext: NSManagedObjectContext
    var sectionNameKeyPath: String?
    var cacheName: String?
    var delegate: Any?
    var fetchedObjects: [Any]?
    init(fetchRequest: NSFetchRequest, managedObjectContext context: NSManagedObjectContext, sectionNameKeyPath: String?, cacheName: String?) {
        self.fetchRequest = fetchRequest
        managedObjectContext = context
        self.sectionNameKeyPath = sectionNameKeyPath
        self.cacheName = cacheName
    }
    var sections: [NSFetchedResultsSectionInfo]? {
        fetchedObjects.map { [NSFetchedResultsSectionInfo(name: "", objects: $0)] }
    }
    func performFetch() throws { fetchedObjects = try managedObjectContext.fetch(fetchRequest) }
    func object(at indexPath: IndexPath) -> Any { fetchedObjects![indexPath.row] }
}

// `@FetchRequest(sortDescriptors:)`: the runtime runs it like a `@Query`.
struct FetchRequest<Result> {
    var _descriptor: NSFetchRequest
    var _results: Any = []
    var wrappedValue: Any { _results }
    init(sortDescriptors: [Any], predicate: NSPredicate? = nil, animation: Any? = nil) {
        self.init(entity: nil, sortDescriptors: sortDescriptors, predicate: predicate)
    }
    init(entity: NSEntityDescription?, sortDescriptors: [Any], predicate: NSPredicate? = nil, animation: Any? = nil) {
        _descriptor = NSFetchRequest()
        _descriptor.entity = entity
        _descriptor.sortDescriptors = sortDescriptors
        _descriptor.predicate = predicate
    }
    init(fetchRequest: NSFetchRequest, animation: Any? = nil) { _descriptor = fetchRequest }
    func _run(_ context: Any, _ type: Any?) -> FetchRequest {
        var request = self
        request._results = context._fetch(_descriptor, type ?? _descriptor._type)
        return request
    }
}

extension EnvironmentValues {
    var managedObjectContext: NSManagedObjectContext {
        get {
            if let set = _values["managedObjectContext"] { return set[0] }
            return NSManagedObjectContext._unset
        }
        set { _values["managedObjectContext"] = [newValue] }
    }
}

extension NSManagedObjectContext {
    static let _unset = NSManagedObjectContext()
}

extension Notification.Name {
    static let NSManagedObjectContextObjectsDidChange = Notification.Name("NSObjectsChangedInManagingContextNotification")
    static let NSManagedObjectContextDidSave = Notification.Name("NSManagingContextDidSaveChangesNotification")
    static let NSPersistentStoreRemoteChange = Notification.Name("NSPersistentStoreRemoteChangeNotification")
}
