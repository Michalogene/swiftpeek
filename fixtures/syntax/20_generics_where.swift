struct Box<T: Hashable>: Hashable where T: Sendable {
    var value: T
    func map<U>(_ f: (T) throws -> U) rethrows -> U where U: Hashable { try f(value) }
}
