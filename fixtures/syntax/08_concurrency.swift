@MainActor final class VM {
    nonisolated(unsafe) var cache: [Int] = []
    func load() async throws -> [Int] {
        async let a = fetch(1)
        async let b = fetch(2)
        return try await [a, b]
    }
    func fetch(_ i: Int) async throws -> Int { try await Task.sleep(for: .seconds(1)); return i }
}
func send(_ x: sending NonSendable) {}
