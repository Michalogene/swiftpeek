func all<each T: Equatable>(_ a: repeat each T, _ b: repeat each T) -> Bool {
    for (x, y) in repeat (each a, each b) { if x != y { return false } }
    return true
}
