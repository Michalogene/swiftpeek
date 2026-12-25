import SwiftUI

struct Restaurant: Identifiable, Hashable {
    let id: Int
    let name: String
    let emoji: String
    let tags: [String]
    let rating: Double
    let minutes: ClosedRange<Int>
    let fee: Double
    let palette: [Color]
    var isFavorite = false
}

struct FoodCategory: Identifiable {
    var id: String { name }
    let name: String
    let emoji: String
}

struct FoodDeliveryView: View {
    @State private var search = ""
    @State private var selectedCategory = "Pizza"
    @State private var cartCount = 3
    @State private var restaurants = [
        Restaurant(id: 1, name: "Bella Napoli", emoji: "🍕", tags: ["Pizza", "Italian"], rating: 4.8, minutes: 20...30, fee: 0, palette: [.red, .orange], isFavorite: true),
        Restaurant(id: 2, name: "Green Bowl", emoji: "🥗", tags: ["Healthy", "Vegan"], rating: 4.6, minutes: 15...25, fee: 1.99, palette: [.green, .mint]),
        Restaurant(id: 3, name: "Tokyo Street", emoji: "🍜", tags: ["Ramen", "Japanese"], rating: 4.9, minutes: 30...45, fee: 2.49, palette: [.indigo, .purple]),
    ]

    private let categories = [
        FoodCategory(name: "Pizza", emoji: "🍕"), FoodCategory(name: "Burgers", emoji: "🍔"),
        FoodCategory(name: "Sushi", emoji: "🍣"), FoodCategory(name: "Salads", emoji: "🥗"),
        FoodCategory(name: "Dessert", emoji: "🍰"), FoodCategory(name: "Coffee", emoji: "☕️"),
    ]

    var body: some View {
        TabView {
            Tab("Home", systemImage: "house.fill") { home }
            Tab("Search", systemImage: "magnifyingglass", role: .search) { Text("Search") }
            Tab("Orders", systemImage: "bag") { Text("Orders") }
                .badge(2)
            Tab("Profile", systemImage: "person") { Text("Profile") }
        }
        .tint(.orange)
    }

    private var home: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    addressBar
                    searchField
                    categoryStrip
                    promo
                    Text("Popular near you")
                        .font(.title2.bold())
                        .padding(.horizontal)
                    ForEach($restaurants) { $restaurant in
                        RestaurantCard(restaurant: $restaurant)
                            .padding(.horizontal)
                            .scrollTransition { content, phase in
                                content
                                    .opacity(phase.isIdentity ? 1 : 0.6)
                                    .scaleEffect(phase.isIdentity ? 1 : 0.95)
                            }
                    }
                }
                .padding(.bottom, 80)
            }
            .overlay(alignment: .bottom) { cartBar }
            .toolbar(.hidden, for: .navigationBar)
        }
    }

    private var addressBar: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text("DELIVER TO").font(.caption2.weight(.semibold)).foregroundStyle(.secondary).tracking(1)
                HStack(spacing: 4) {
                    Text("24 Maple Street").font(.headline)
                    Image(systemName: "chevron.down").imageScale(.small).foregroundStyle(.orange)
                }
            }
            Spacer()
            AsyncImage(url: URL(string: "https://example.com/avatar.jpg")) { image in
                image.resizable().scaledToFill()
            } placeholder: {
                Text("MK").font(.subheadline.bold()).foregroundStyle(.white)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(.orange.gradient)
            }
            .frame(width: 42, height: 42)
            .clipShape(.circle)
        }
        .padding(.horizontal)
    }

    private var searchField: some View {
        HStack {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("Restaurants, dishes…", text: $search)
            Divider().frame(height: 20)
            Image(systemName: "slider.horizontal.3").foregroundStyle(.orange)
        }
        .padding(12)
        .background(Color(.systemGray6), in: .rect(cornerRadius: 14))
        .padding(.horizontal)
    }

    private var categoryStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 14) {
                ForEach(categories) { category in
                    let isSelected = category.name == selectedCategory
                    VStack(spacing: 8) {
                        Text(category.emoji)
                            .font(.system(size: 30))
                            .frame(width: 64, height: 64)
                            .background(isSelected ? Color.orange.opacity(0.2) : Color(.systemGray6))
                            .clipShape(RoundedRectangle(cornerRadius: 20))
                            .overlay {
                                if isSelected {
                                    RoundedRectangle(cornerRadius: 20).stroke(.orange, lineWidth: 2)
                                }
                            }
                        Text(category.name)
                            .font(.caption.weight(isSelected ? .bold : .regular))
                    }
                    .onTapGesture { selectedCategory = category.name }
                    .sensoryFeedback(.selection, trigger: selectedCategory)
                }
            }
            .padding(.horizontal)
        }
    }

    private var promo: some View {
        HStack {
            VStack(alignment: .leading, spacing: 8) {
                Text("Free delivery\nall weekend")
                    .font(.title3.weight(.heavy))
                Text("Use code **WEEKEND**").font(.footnote)
                Button("Order now") {}
                    .buttonStyle(.borderedProminent)
                    .buttonBorderShape(.capsule)
                    .tint(.black)
                    .controlSize(.small)
            }
            Spacer()
            Text("🛵").font(.system(size: 72)).rotationEffect(.degrees(-8))
        }
        .padding(18)
        .background(
            LinearGradient(colors: [.yellow, .orange], startPoint: .leading, endPoint: .trailing),
            in: RoundedRectangle(cornerRadius: 24)
        )
        .padding(.horizontal)
    }

    private var cartBar: some View {
        Button {} label: {
            HStack {
                Text("\(cartCount)")
                    .font(.footnote.bold())
                    .frame(width: 26, height: 26)
                    .background(.white.opacity(0.25), in: .circle)
                Text("View cart").fontWeight(.semibold)
                Spacer()
                Text(34.5, format: .currency(code: "EUR")).fontWeight(.semibold)
            }
            .padding(.horizontal, 6)
        }
        .buttonStyle(.borderedProminent)
        .controlSize(.large)
        .shadow(radius: 10, y: 4)
        .padding()
    }
}

struct RestaurantCard: View {
    @Binding var restaurant: Restaurant

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ZStack {
                LinearGradient(colors: restaurant.palette, startPoint: .topLeading, endPoint: .bottomTrailing)
                Text(restaurant.emoji).font(.system(size: 80))
            }
            .frame(height: 150)
            .clipShape(.rect(cornerRadius: 20))
            .overlay(alignment: .topTrailing) {
                Button {
                    restaurant.isFavorite.toggle()
                } label: {
                    Image(systemName: "heart")
                        .symbolVariant(restaurant.isFavorite ? .fill : .none)
                        .foregroundStyle(restaurant.isFavorite ? .red : .primary)
                        .padding(9)
                        .background(.regularMaterial, in: .circle)
                }
                .padding(10)
            }
            HStack {
                Text(restaurant.name).font(.headline)
                Spacer()
                Label(restaurant.rating.formatted(.number.precision(.fractionLength(1))), systemImage: "star.fill")
                    .font(.subheadline.bold())
                    .foregroundStyle(.orange)
            }
            HStack(spacing: 6) {
                Text("\(restaurant.minutes.lowerBound)–\(restaurant.minutes.upperBound) min")
                Text("•")
                Text(restaurant.fee == 0 ? "Free delivery" : restaurant.fee.formatted(.currency(code: "EUR")))
                Text("•")
                Text(restaurant.tags, format: .list(type: .and, width: .narrow))
            }
            .font(.subheadline)
            .foregroundStyle(.secondary)
            .lineLimit(1)
        }
    }
}

#Preview {
    FoodDeliveryView()
}
