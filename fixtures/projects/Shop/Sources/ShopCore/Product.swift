import Foundation

public struct Product {
    public let name: String
    public let cents: Int

    public init(name: String, cents: Int) {
        self.name = name
        self.cents = cents
    }

    public static let sample = Product(name: "Peek Lamp", cents: 4900)

    public var priceText: String {
        "$\(cents / 100)"
    }
}
