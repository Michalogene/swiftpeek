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
