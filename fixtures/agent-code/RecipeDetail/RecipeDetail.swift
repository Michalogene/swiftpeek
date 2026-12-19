import SwiftUI

enum RecipeTab: String, CaseIterable, Identifiable {
    case ingredients = "Ingredients"
    case method = "Method"

    var id: String { rawValue }
}

struct Ingredient: Identifiable, Hashable {
    let id = UUID()
    let amount: String
    let name: String
}

struct RecipeStep: Identifiable, Hashable {
    let id = UUID()
    let number: Int
    let text: String
    let minutes: Int?
}

struct Recipe: Identifiable, Hashable {
    let id = UUID()
    let title: String
    let subtitle: String
    let cuisine: String
    let rating: Double
    let prepMinutes: Int
    let cookMinutes: Int
    let servings: Int
    let heroColors: [Color]
    let heroSymbol: String
    let ingredients: [Ingredient]
    let steps: [RecipeStep]

    static let sample = Recipe(
        title: "Miso Glazed Salmon",
        subtitle: "Sticky, glossy, and ready in under thirty minutes",
        cuisine: "Japanese",
        rating: 4.8,
        prepMinutes: 10,
        cookMinutes: 18,
        servings: 2,
        heroColors: [
            Color(red: 0.98, green: 0.62, blue: 0.35),
            Color(red: 0.55, green: 0.18, blue: 0.20)
        ],
        heroSymbol: "fish.fill",
        ingredients: [
            Ingredient(amount: "2 fillets", name: "Salmon, skin on"),
            Ingredient(amount: "3 tbsp", name: "White miso paste"),
            Ingredient(amount: "2 tbsp", name: "Mirin"),
            Ingredient(amount: "1 tbsp", name: "Soy sauce"),
            Ingredient(amount: "1 tsp", name: "Grated ginger"),
            Ingredient(amount: "1 bunch", name: "Scallions, sliced")
        ],
        steps: [
            RecipeStep(number: 1, text: "Whisk miso, mirin, soy and ginger until smooth.", minutes: nil),
            RecipeStep(number: 2, text: "Pat salmon dry and brush the glaze over the flesh side.", minutes: 3),
            RecipeStep(number: 3, text: "Rest 10 minutes in the fridge so the glaze sets.", minutes: 10),
            RecipeStep(number: 4, text: "Broil skin side up until the glaze caramelises and bubbles.", minutes: 8),
            RecipeStep(number: 5, text: "Scatter scallions and serve over steamed rice.", minutes: nil)
        ]
    )
}

struct RecipeDetail: View {
    let recipe: Recipe
    @Namespace private var tabNamespace
    @State private var selectedTab: RecipeTab = .ingredients
    @State private var servings: Int
    @State private var isFavorite = false
    @State private var checkedSteps: Set<UUID> = []

    init(recipe: Recipe = .sample) {
        self.recipe = recipe
        _servings = State(initialValue: recipe.servings)
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                parallaxHeader
                VStack(alignment: .leading, spacing: 20) {
                    titleBlock
                    statsRow
                    servingsStepper
                    tabPicker
                    tabContent
                }
                .padding(20)
                .background(Color(uiColor: .systemBackground))
            }
        }
        .ignoresSafeArea(edges: .top)
        .background(Color(uiColor: .systemBackground))
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    withAnimation(.spring) {
                        isFavorite.toggle()
                    }
                } label: {
                    Image(systemName: isFavorite ? "heart.fill" : "heart")
                        .contentTransition(.symbolEffect(.replace))
                        .foregroundStyle(isFavorite ? Color.red : Color.primary)
                }
            }
        }
        .toolbarBackground(.hidden, for: .navigationBar)
        .sensoryFeedback(.selection, trigger: selectedTab)
    }

    private var parallaxHeader: some View {
        ZStack(alignment: .bottomLeading) {
            LinearGradient(colors: recipe.heroColors, startPoint: .topLeading, endPoint: .bottomTrailing)
            Image(systemName: recipe.heroSymbol)
                .font(.system(size: 120, weight: .thin))
                .foregroundStyle(.white.opacity(0.35))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            Text(recipe.cuisine.uppercased())
                .font(.caption.bold())
                .foregroundStyle(.white)
                .padding(8)
                .background(.black.opacity(0.25), in: Capsule())
                .padding(20)
        }
        .frame(height: 340)
        .visualEffect { content, proxy in
            let minY = proxy.frame(in: .scrollView(axis: .vertical)).minY
            return content
                .offset(y: minY > 0 ? -minY * 0.5 : 0)
                .scaleEffect(minY > 0 ? 1 + minY / 500 : 1, anchor: .bottom)
        }
        .clipped()
    }

    private var titleBlock: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(recipe.title)
                .font(.largeTitle.bold())
            Text(recipe.subtitle)
                .font(.subheadline)
                .foregroundStyle(.secondary)
            Label(recipe.rating.formatted(.number.precision(.fractionLength(1))), systemImage: "star.fill")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(.yellow)
        }
    }

    private var statsRow: some View {
        HStack(spacing: 10) {
            statCell(title: "Prep", value: "\(recipe.prepMinutes) min", symbol: "timer")
            statCell(title: "Cook", value: "\(recipe.cookMinutes) min", symbol: "flame")
            statCell(title: "Serves", value: "\(servings)", symbol: "person.2")
        }
    }

    private func statCell(title: String, value: String, symbol: String) -> some View {
        VStack(spacing: 4) {
            Image(systemName: symbol)
                .foregroundStyle(.orange)
            Text(value)
                .font(.headline.monospacedDigit())
                .contentTransition(.numericText())
            Text(title)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 12)
        .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 14))
    }

    private var servingsStepper: some View {
        Stepper("Servings: \(servings)", value: $servings, in: 1...12)
            .animation(.snappy, value: servings)
    }

    private var tabPicker: some View {
        HStack(spacing: 0) {
            ForEach(RecipeTab.allCases) { tab in
                Button {
                    withAnimation(.spring(duration: 0.45, bounce: 0.2)) {
                        selectedTab = tab
                    }
                } label: {
                    Text(tab.rawValue)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(selectedTab == tab ? Color.white : Color.secondary)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 10)
                        .background {
                            if selectedTab == tab {
                                Capsule()
                                    .fill(Color.accentColor)
                                    .matchedGeometryEffect(id: "tabIndicator", in: tabNamespace)
                            }
                        }
                }
                .buttonStyle(.plain)
            }
        }
        .padding(4)
        .background(Color(uiColor: .tertiarySystemFill), in: Capsule())
    }

    @ViewBuilder
    private var tabContent: some View {
        switch selectedTab {
        case .ingredients:
            VStack(alignment: .leading, spacing: 12) {
                ForEach(recipe.ingredients) { ingredient in
                    HStack {
                        Text(ingredient.amount)
                            .font(.body.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .frame(width: 110, alignment: .leading)
                        Text(ingredient.name)
                        Spacer()
                    }
                }
            }
            .transition(.opacity.combined(with: .move(edge: .leading)))
        case .method:
            VStack(alignment: .leading, spacing: 16) {
                ForEach(recipe.steps) { step in
                    stepRow(step)
                }
            }
            .transition(.opacity.combined(with: .move(edge: .trailing)))
        }
    }

    private func stepRow(_ step: RecipeStep) -> some View {
        let isChecked = checkedSteps.contains(step.id)
        return HStack(alignment: .top, spacing: 14) {
            Text("\(step.number)")
                .font(.headline)
                .foregroundStyle(.white)
                .frame(width: 30, height: 30)
                .background(Color.accentColor.gradient, in: Circle())
            VStack(alignment: .leading, spacing: 4) {
                Text(step.text)
                    .strikethrough(isChecked)
                    .foregroundStyle(isChecked ? Color.secondary : Color.primary)
                if let minutes = step.minutes {
                    Label("\(minutes) min", systemImage: "clock")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            Spacer()
            Image(systemName: isChecked ? "checkmark.circle.fill" : "circle")
                .font(.title3)
                .foregroundStyle(isChecked ? Color.green : Color.secondary)
                .contentTransition(.symbolEffect(.replace))
        }
        .contentShape(.rect)
        .onTapGesture {
            withAnimation(.snappy) {
                if isChecked {
                    checkedSteps.remove(step.id)
                } else {
                    checkedSteps.insert(step.id)
                }
            }
        }
    }
}

#Preview {
    NavigationStack {
        RecipeDetail()
    }
}

#Preview("Dark") {
    NavigationStack {
        RecipeDetail(recipe: .sample)
    }
    .preferredColorScheme(.dark)
}
