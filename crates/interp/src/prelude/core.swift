// SwiftPeek interpreter prelude: standard-library types written in Swift (ADR-0007).
// Parsed once and appended after the project's files; a project declaration of the same
// name wins.

enum Result<Success, Failure> {
    case success(Success)
    case failure(Failure)

    func get() throws -> Success {
        switch self {
        case .success(let value): return value
        case .failure(let error): throw error
        }
    }

    func map<NewSuccess>(_ transform: (Success) -> NewSuccess) -> Result<NewSuccess, Failure> {
        switch self {
        case .success(let value): return .success(transform(value))
        case .failure(let error): return .failure(error)
        }
    }

    func mapError<NewFailure>(_ transform: (Failure) -> NewFailure) -> Result<Success, NewFailure> {
        switch self {
        case .success(let value): return .success(value)
        case .failure(let error): return .failure(transform(error))
        }
    }

    func flatMap<NewSuccess>(_ transform: (Success) -> Result<NewSuccess, Failure>) -> Result<NewSuccess, Failure> {
        switch self {
        case .success(let value): return transform(value)
        case .failure(let error): return .failure(error)
        }
    }
}

// `OptionSet`: an array literal of options is one value (`eval_options`).
protocol OptionSet {}

extension OptionSet {
    var isEmpty: Bool { rawValue == 0 }
    func contains(_ member: Self) -> Bool { rawValue & member.rawValue == member.rawValue }
    func union(_ other: Self) -> Self { Self(rawValue: rawValue | other.rawValue) }
    func intersection(_ other: Self) -> Self { Self(rawValue: rawValue & other.rawValue) }
    func subtracting(_ other: Self) -> Self { Self(rawValue: rawValue & ~other.rawValue) }
    func symmetricDifference(_ other: Self) -> Self { Self(rawValue: rawValue ^ other.rawValue) }
    func isSubset(of other: Self) -> Bool { rawValue & other.rawValue == rawValue }
    func isSuperset(of other: Self) -> Bool { contains(other) }
    func isDisjoint(with other: Self) -> Bool { rawValue & other.rawValue == 0 }
    mutating func insert(_ member: Self) { self = union(member) }
    mutating func remove(_ member: Self) { self = subtracting(member) }
    mutating func update(with member: Self) { self = union(member) }
    mutating func formUnion(_ other: Self) { self = union(other) }
    mutating func formIntersection(_ other: Self) { self = intersection(other) }
    mutating func subtract(_ other: Self) { self = subtracting(other) }
}

// `NavigationPath`: a type-erased list of pushed values; the runtime reads `elements`.
struct NavigationPath: Hashable {
    var elements: [Any] = []

    init() {}

    init(_ elements: [Any]) {
        self.elements = elements
    }

    var count: Int { elements.count }
    var isEmpty: Bool { elements.isEmpty }

    mutating func append(_ value: Any) {
        elements.append(value)
    }

    mutating func removeLast(_ k: Int = 1) {
        elements.removeLast(k)
    }

    mutating func removeAll() {
        elements.removeAll()
    }
}

struct ObjectIdentifier: Hashable {
    let _object: Any
    init(_ object: Any) { _object = object }
}

// Iterators written by hand.

class AnyIterator<Element>: Sequence, IteratorProtocol {
    var _next: () -> Element?
    init(_ next: @escaping () -> Element?) { _next = next }
    func next() -> Element? { _next() }
    func makeIterator() -> AnyIterator<Element> { self }
}

struct IndexingIterator<Element> {
    var _items: [Element]
    var _index = 0
    mutating func next() -> Element? {
        if _index >= _items.count { return nil }
        _index += 1
        return _items[_index - 1]
    }
}

extension Sequence {
    func makeIterator() -> IndexingIterator<Element> { IndexingIterator(_items: Array(self)) }
}
