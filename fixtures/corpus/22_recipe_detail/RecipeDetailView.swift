import SwiftUI

struct Ingredient: Identifiable {
    let id = UUID()
    let name: String
    let grams: Double
}

struct RecipeDetailView: View {
    let title = "Lemon Ricotta Pancakes"
    let baseServings = 2
    let ingredients = [
        Ingredient(name: "Ricotta", grams: 250),
        Ingredient(name: "Flour", grams: 120),
        Ingredient(name: "Milk", grams: 180),
        Ingredient(name: "Sugar", grams: 30),
        Ingredient(name: "Lemon zest", grams: 5),
    ]
    let steps = [
        "Whisk the ricotta, milk and egg yolks.",
        "Fold in the flour, sugar and lemon zest.",
        "Beat the whites and fold them in gently.",
        "Cook on a buttered pan, 2 minutes per side.",
    ]

    @State private var servings = 2
    @State private var isFavorite = false

    private var factor: Double { Double(servings) / Double(baseServings) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                ZStack(alignment: .bottomLeading) {
                    LinearGradient(
                        colors: [.yellow.opacity(0.8), .orange],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                    .frame(height: 200)
                    Text(title)
                        .font(.title.bold())
                        .foregroundStyle(.white)
                        .padding()
                }
                .clipShape(RoundedRectangle(cornerRadius: 16))

                HStack(spacing: 16) {
                    Label("25 min", systemImage: "clock")
                    Label("Easy", systemImage: "chart.bar")
                    Spacer()
                    Button {
                        isFavorite.toggle()
                    } label: {
                        Image(systemName: isFavorite ? "heart.fill" : "heart")
                            .foregroundStyle(isFavorite ? .red : .secondary)
                    }
                    .accessibilityLabel("Favorite")
                }
                .font(.subheadline)

                Stepper("Servings: \(servings)", value: $servings, in: 1...8)

                VStack(alignment: .leading, spacing: 8) {
                    Text("Ingredients")
                        .font(.headline)
                    ForEach(ingredients) { item in
                        HStack {
                            Text(item.name)
                            Spacer()
                            Text("\(Int((item.grams * factor).rounded())) g")
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        }
                        Divider()
                    }
                }

                VStack(alignment: .leading, spacing: 12) {
                    Text("Steps")
                        .font(.headline)
                    ForEach(Array(steps.enumerated()), id: \.offset) { index, step in
                        HStack(alignment: .firstTextBaseline, spacing: 12) {
                            Text("\(index + 1)")
                                .font(.caption.bold())
                                .frame(width: 22, height: 22)
                                .background(Circle().fill(Color.orange.opacity(0.2)))
                            Text(step)
                        }
                    }
                }
            }
            .padding()
        }
    }
}

#Preview {
    RecipeDetailView()
}
