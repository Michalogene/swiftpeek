import Foundation

/// Referenced from the project directory (`sourceTree = SOURCE_ROOT`).
struct Store {
    let title: String
    let items: Int

    static let demo = Store(title: "Peek Store", items: 12)
}
