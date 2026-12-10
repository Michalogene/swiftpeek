import SwiftUI

struct Product: Identifiable {
    let id: Int
    let name: String
    let price: Decimal
    let color: Color
    let symbol: String
}

struct ProductGridView: View {
    private let products: [Product] = [
        Product(id: 1, name: "Trail Runner", price: 129, color: .orange, symbol: "shoeprints.fill"),
        Product(id: 2, name: "Day Pack", price: 89.5, color: .teal, symbol: "backpack.fill"),
        Product(id: 3, name: "Water Bottle", price: 24, color: .blue, symbol: "waterbottle.fill"),
        Product(id: 4, name: "Rain Shell", price: 199, color: .indigo, symbol: "cloud.rain.fill"),
        Product(id: 5, name: "Headlamp", price: 45, color: .yellow, symbol: "flashlight.on.fill"),
        Product(id: 6, name: "Trek Poles", price: 79, color: .green, symbol: "figure.hiking"),
    ]

    private let columns = [GridItem(.adaptive(minimum: 150), spacing: 16)]
    @State private var favorites: Set<Int> = [2]

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: columns, spacing: 16) {
                    ForEach(products) { product in
                        VStack(alignment: .leading, spacing: 8) {
                            RoundedRectangle(cornerRadius: 16, style: .continuous)
                                .fill(product.color.gradient)
                                .aspectRatio(1, contentMode: .fit)
                                .overlay {
                                    Image(systemName: product.symbol)
                                        .font(.system(size: 44))
                                        .foregroundStyle(.white)
                                }
                                .overlay(alignment: .topTrailing) {
                                    Button {
                                        toggleFavorite(product.id)
                                    } label: {
                                        Image(systemName: favorites.contains(product.id) ? "heart.fill" : "heart")
                                            .foregroundStyle(.white)
                                            .padding(8)
                                    }
                                }
                            Text(product.name)
                                .font(.subheadline.weight(.semibold))
                                .lineLimit(1)
                            Text(product.price, format: .currency(code: "USD"))
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .padding()
            }
            .navigationTitle("Gear")
        }
    }

    private func toggleFavorite(_ id: Int) {
        if favorites.contains(id) {
            favorites.remove(id)
        } else {
            favorites.insert(id)
        }
    }
}

#Preview {
    ProductGridView()
}
