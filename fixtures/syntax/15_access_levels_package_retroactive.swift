package struct P {}
extension Int: @retroactive Identifiable { public var id: Int { self } }
fileprivate let x = 1
