import SwiftUI
import ShopCore
import DesignKit

/// A product card drawn with its target's resources: a loose PNG banner (@1x and @2x), loose
/// JPEG photos (baseline and progressive), a color of the target's catalog and a bundled JSON
/// file through `Bundle.module`, and a view and a color of the local DesignKit package.
public struct ProductCard: View {
    let product: Product

    public init(product: Product) {
        self.product = product
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Image("banner", bundle: .module)
                .resizable()
                .frame(height: 40)
            HStack(spacing: 10) {
                Image("photo", bundle: .module)
                    .resizable()
                    .frame(width: 80, height: 60)
                Image("sunset.jpg", bundle: .module)
                    .resizable()
                    .frame(width: 80, height: 60)
            }
            Text(product.name)
                .font(.headline)
                .foregroundStyle(Color("accent", bundle: .module))
            Text(product.priceText)
            PillButton(title: "Add to cart")
            Text(Bundle.module.url(forResource: "catalog", withExtension: "json") == nil ? "no catalog" : "catalog bundled")
                .font(.caption)
        }
        .padding()
    }
}

#Preview {
    ProductCard(product: .sample)
}
