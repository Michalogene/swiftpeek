@resultBuilder enum ArrayBuilder {
    static func buildBlock(_ c: Int...) -> [Int] { c }
}
@ArrayBuilder func numbers() -> [Int] { 1; 2; 3 }
