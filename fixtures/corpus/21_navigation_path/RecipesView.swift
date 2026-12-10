import SwiftUI

struct Recipe: Identifiable, Hashable {
    let id: Int
    let name: String
    let minutes: Int
    let ingredients: [String]
}

enum Route: Hashable {
    case recipe(Recipe)
    case ingredient(String)
}

struct RecipesView: View {
    @State private var path: [Route] = []
    @State private var editing: Recipe?

    private let recipes = [
        Recipe(id: 1, name: "Shakshuka", minutes: 30, ingredients: ["Eggs", "Tomatoes", "Peppers", "Cumin"]),
        Recipe(id: 2, name: "Miso Soup", minutes: 15, ingredients: ["Dashi", "Miso", "Tofu", "Scallions"]),
        Recipe(id: 3, name: "Pesto Pasta", minutes: 20, ingredients: ["Pasta", "Basil", "Pine nuts", "Parmesan"]),
    ]

    var body: some View {
        NavigationStack(path: $path) {
            List(recipes) { recipe in
                NavigationLink(value: Route.recipe(recipe)) {
                    LabeledContent(recipe.name, value: "\(recipe.minutes) min")
                }
            }
            .navigationTitle("Recipes")
            .navigationDestination(for: Route.self) { route in
                switch route {
                case .recipe(let recipe):
                    RecipeDetail(recipe: recipe, onEdit: { editing = recipe })
                case .ingredient(let name):
                    Text("All recipes with \(name)")
                        .navigationTitle(name)
                }
            }
            .sheet(item: $editing) { recipe in
                EditRecipeSheet(recipe: recipe)
            }
            .toolbar {
                if !path.isEmpty {
                    Button("Home") {
                        path.removeAll()
                    }
                }
            }
        }
    }
}

struct RecipeDetail: View {
    let recipe: Recipe
    let onEdit: () -> Void

    var body: some View {
        List {
            Section("Ingredients") {
                ForEach(recipe.ingredients, id: \.self) { ingredient in
                    NavigationLink(ingredient, value: Route.ingredient(ingredient))
                }
            }
        }
        .navigationTitle(recipe.name)
        .toolbar {
            Button("Edit", action: onEdit)
        }
    }
}

struct EditRecipeSheet: View {
    @Environment(\.dismiss) private var dismiss
    let recipe: Recipe
    @State private var minutes: Int

    init(recipe: Recipe) {
        self.recipe = recipe
        _minutes = State(initialValue: recipe.minutes)
    }

    var body: some View {
        NavigationStack {
            Form {
                Stepper("\(minutes) minutes", value: $minutes, in: 5...180, step: 5)
            }
            .navigationTitle("Edit \(recipe.name)")
            .toolbar {
                Button("Done") { dismiss() }
            }
        }
    }
}

#Preview {
    RecipesView()
}
