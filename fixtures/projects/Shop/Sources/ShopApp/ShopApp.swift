import SwiftUI
import ShopUI

@main
struct ShopApp: App {
    var body: some Scene {
        WindowGroup {
            ProductCard(product: .sample)
        }
    }
}
