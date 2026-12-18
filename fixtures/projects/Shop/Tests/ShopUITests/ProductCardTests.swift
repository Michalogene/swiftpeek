import XCTest
@testable import ShopUI

final class ProductCardTests: XCTestCase {
    func testSample() {
        XCTAssertEqual(Product.sample.cents, 4900)
    }
}
