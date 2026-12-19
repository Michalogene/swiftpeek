import SwiftUI

struct Product: Identifiable, Codable, Hashable {
    let id: Int
    let name: String
    let brand: String
    let category: String
    let price: Double
    let rating: Double
    let reviewCount: Int
    let inStock: Bool
    let symbol: String
    let tags: [String]
}

enum CatalogSort: String, CaseIterable, Identifiable {
    case featured = "Featured"
    case priceLow = "Price: low to high"
    case priceHigh = "Price: high to low"
    case rating = "Top rated"

    var id: String { rawValue }
}

enum CatalogLoader {
    static func load() throws -> [Product] {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode([Product].self, from: Data(sampleJSON.utf8))
    }

    static let sampleJSON = """
    [
      {"id": 1, "name": "Aeropress Go", "brand": "Aerobie", "category": "Kitchen", "price": 44.95, "rating": 4.7, "review_count": 1832, "in_stock": true, "symbol": "cup.and.saucer.fill", "tags": ["coffee", "travel"]},
      {"id": 2, "name": "Merino Crew Sweater", "brand": "Northfold", "category": "Apparel", "price": 118.00, "rating": 4.5, "review_count": 642, "in_stock": true, "symbol": "tshirt.fill", "tags": ["wool", "winter"]},
      {"id": 3, "name": "Canvas Field Bag", "brand": "Hollis & Dane", "category": "Bags", "price": 89.00, "rating": 4.8, "review_count": 311, "in_stock": false, "symbol": "bag.fill", "tags": ["canvas", "everyday"]},
      {"id": 4, "name": "Cast Iron Skillet", "brand": "Ferrum", "category": "Kitchen", "price": 62.50, "rating": 4.9, "review_count": 2904, "in_stock": true, "symbol": "frying.pan.fill", "tags": ["cookware", "heavy"]},
      {"id": 5, "name": "Noise-Cancel Pro", "brand": "Quietmark", "category": "Electronics", "price": 299.00, "rating": 4.4, "review_count": 987, "in_stock": true, "symbol": "headphones", "tags": ["audio", "wireless"]},
      {"id": 6, "name": "Trail Runner 2", "brand": "Stride Labs", "category": "Footwear", "price": 139.99, "rating": 4.3, "review_count": 455, "in_stock": true, "symbol": "figure.run", "tags": ["running", "trail"]},
      {"id": 7, "name": "Linen Throw Blanket", "brand": "Casa Vell", "category": "Home", "price": 58.00, "rating": 4.6, "review_count": 208, "in_stock": true, "symbol": "bed.double.fill", "tags": ["linen", "bedroom"]},
      {"id": 8, "name": "Pocket Field Notebook", "brand": "Paperwise", "category": "Stationery", "price": 12.50, "rating": 4.8, "review_count": 3120, "in_stock": true, "symbol": "book.closed.fill", "tags": ["paper", "travel"]},
      {"id": 9, "name": "Ceramic Pour-Over", "brand": "Ferrum", "category": "Kitchen", "price": 36.00, "rating": 4.4, "review_count": 176, "in_stock": false, "symbol": "drop.fill", "tags": ["coffee", "ceramic"]},
      {"id": 10, "name": "Smart Desk Lamp", "brand": "Lumen & Co", "category": "Home", "price": 129.00, "rating": 4.2, "review_count": 530, "in_stock": true, "symbol": "lamp.desk.fill", "tags": ["lighting", "office"]}
    ]
    """
}

@Observable
@MainActor
final class CatalogModel {
    var products: [Product] = []
    var query = ""
    var category: String?
    var maxPrice: Double = 350
    var inStockOnly = false
    var sort: CatalogSort = .featured

    var categories: [String] {
        Array(Set(products.map(\.category))).sorted()
    }

    var results: [Product] {
        let filtered = products.filter(matches)
        switch sort {
        case .featured: return filtered
        case .priceLow: return filtered.sorted { $0.price < $1.price }
        case .priceHigh: return filtered.sorted { $0.price > $1.price }
        case .rating: return filtered.sorted { $0.rating > $1.rating }
        }
    }

    func load() {
        guard products.isEmpty else { return }
        products = (try? CatalogLoader.load()) ?? []
    }

    private func matches(_ product: Product) -> Bool {
        let textMatch = query.isEmpty
            || product.name.localizedCaseInsensitiveContains(query)
            || product.tags.contains { $0.localizedCaseInsensitiveContains(query) }
        let categoryMatch = category == nil || product.category == category
        let stockMatch = !inStockOnly || product.inStock
        return textMatch && categoryMatch && stockMatch && product.price <= maxPrice
    }
}

struct ProductCatalog: View {
    @State private var model = CatalogModel()
    @State private var showingFilters = false
    @State private var selected: Product?

    private let columns = [GridItem(.adaptive(minimum: 160), spacing: 16)]

    var body: some View {
        NavigationStack {
            ScrollView {
                if model.results.isEmpty {
                    ContentUnavailableView.search(text: model.query)
                        .padding(.top, 60)
                } else {
                    LazyVGrid(columns: columns, spacing: 16) {
                        ForEach(model.results) { product in
                            ProductCard(product: product)
                                .onTapGesture {
                                    selected = product
                                }
                        }
                    }
                    .padding()
                    .animation(.smooth, value: model.results)
                }
            }
            .background(Color(uiColor: .systemGroupedBackground))
            .navigationTitle("Shop")
            .searchable(text: $model.query, prompt: "Search products or tags")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    sortMenu
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Filters", systemImage: "line.3.horizontal.decrease.circle") {
                        showingFilters = true
                    }
                }
            }
            .sheet(isPresented: $showingFilters) {
                FilterSheet(model: model)
                    .presentationDetents([.medium])
            }
            .sheet(item: $selected) { product in
                ProductDetailSheet(product: product)
            }
            .task {
                model.load()
            }
        }
    }

    private var sortMenu: some View {
        Menu {
            Picker("Sort", selection: $model.sort) {
                ForEach(CatalogSort.allCases) { option in
                    Text(option.rawValue).tag(option)
                }
            }
        } label: {
            Label("Sort", systemImage: "arrow.up.arrow.down")
        }
    }
}

private struct ProductCard: View {
    let product: Product

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ZStack(alignment: .topTrailing) {
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .fill(Color(uiColor: .tertiarySystemFill))
                    .aspectRatio(1, contentMode: .fit)
                    .overlay {
                        Image(systemName: product.symbol)
                            .font(.system(size: 52))
                            .foregroundStyle(.secondary)
                    }
                if !product.inStock {
                    Text("Sold out")
                        .font(.caption2.bold())
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(.regularMaterial, in: Capsule())
                        .padding(8)
                }
            }
            Text(product.brand.uppercased())
                .font(.caption2.weight(.semibold))
                .foregroundStyle(.secondary)
            Text(product.name)
                .font(.subheadline.weight(.medium))
                .lineLimit(2)
            HStack {
                Text(product.price, format: .currency(code: "USD"))
                    .font(.headline.monospacedDigit())
                Spacer()
                Label(product.rating.formatted(.number.precision(.fractionLength(1))), systemImage: "star.fill")
                    .font(.caption)
                    .foregroundStyle(.orange)
            }
        }
        .padding(12)
        .background(
            Color(uiColor: .secondarySystemGroupedBackground),
            in: RoundedRectangle(cornerRadius: 20, style: .continuous)
        )
        .opacity(product.inStock ? 1 : 0.6)
    }
}

private struct FilterSheet: View {
    @Bindable var model: CatalogModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section("Category") {
                    Picker("Category", selection: $model.category) {
                        Text("All").tag(String?.none)
                        ForEach(model.categories, id: \.self) { name in
                            Text(name).tag(Optional(name))
                        }
                    }
                }
                Section("Price") {
                    LabeledContent("Up to") {
                        Text(model.maxPrice, format: .currency(code: "USD"))
                            .monospacedDigit()
                    }
                    Slider(value: $model.maxPrice, in: 10...350, step: 5)
                }
                Section {
                    Toggle("In stock only", isOn: $model.inStockOnly)
                }
            }
            .navigationTitle("Filters")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Reset", role: .destructive) {
                        reset()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        dismiss()
                    }
                }
            }
        }
    }

    private func reset() {
        model.category = nil
        model.maxPrice = 350
        model.inStockOnly = false
    }
}

private struct ProductDetailSheet: View {
    let product: Product
    @State private var addedToBag = false

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Image(systemName: product.symbol)
                        .font(.system(size: 96))
                        .frame(maxWidth: .infinity)
                        .padding(40)
                        .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: 24))
                    Text(product.name)
                        .font(.title.bold())
                    Text("\(product.brand) · \(product.reviewCount) reviews")
                        .foregroundStyle(.secondary)
                    Text(product.price, format: .currency(code: "USD"))
                        .font(.title2.monospacedDigit())
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack {
                            ForEach(product.tags, id: \.self) { tag in
                                Text("#\(tag)")
                                    .font(.caption.weight(.medium))
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 6)
                                    .background(Color.accentColor.opacity(0.12), in: Capsule())
                            }
                        }
                    }
                    Label(
                        product.inStock ? "In stock, ships today" : "Back in stock soon",
                        systemImage: product.inStock ? "shippingbox.fill" : "clock"
                    )
                    .foregroundStyle(product.inStock ? Color.green : Color.orange)
                    Button(addedToBag ? "Added to bag" : (product.inStock ? "Add to bag" : "Notify me")) {
                        addedToBag.toggle()
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                    .frame(maxWidth: .infinity)
                    .disabled(!product.inStock)
                }
                .padding()
            }
            .navigationTitle("Details")
            .navigationBarTitleDisplayMode(.inline)
        }
        .presentationDragIndicator(.visible)
    }
}

#Preview {
    ProductCatalog()
}

#Preview("Detail") {
    ProductDetailSheet(product: try! CatalogLoader.load()[0])
}
