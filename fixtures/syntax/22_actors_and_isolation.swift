actor Counter {
    private var value = 0
    func increment() -> Int { value += 1; return value }
    nonisolated var description: String { "Counter" }
}
global_actor_test: do { }
