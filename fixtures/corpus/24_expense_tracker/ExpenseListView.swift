import SwiftUI
import Observation

enum ExpenseCategory: String, CaseIterable, Identifiable {
    case food = "Food"
    case transport = "Transport"
    case home = "Home"

    var id: Self { self }

    var symbol: String {
        switch self {
        case .food: "fork.knife"
        case .transport: "tram.fill"
        case .home: "house.fill"
        }
    }

    var tint: Color {
        switch self {
        case .food: .orange
        case .transport: .blue
        case .home: .green
        }
    }
}

struct Expense: Identifiable {
    let id = UUID()
    var title: String
    var amount: Double
    var category: ExpenseCategory
}

@Observable
final class ExpenseStore {
    var expenses: [Expense] = [
        Expense(title: "Groceries", amount: 54.20, category: .food),
        Expense(title: "Metro pass", amount: 75.00, category: .transport),
        Expense(title: "Coffee", amount: 3.80, category: .food),
        Expense(title: "Light bulbs", amount: 12.99, category: .home),
    ]

    var total: Double { expenses.reduce(0) { $0 + $1.amount } }

    func expenses(in category: ExpenseCategory) -> [Expense] {
        expenses.filter { $0.category == category }
    }

    func add(_ expense: Expense) {
        expenses.append(expense)
    }

    func delete(_ category: ExpenseCategory, at offsets: IndexSet) {
        let ids = offsets.map { expenses(in: category)[$0].id }
        expenses.removeAll { ids.contains($0.id) }
    }
}

struct ExpenseListView: View {
    @State private var store = ExpenseStore()
    @State private var showingAdd = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    HStack {
                        Text("This month")
                        Spacer()
                        Text(store.total, format: .currency(code: "USD"))
                            .font(.title2.weight(.semibold))
                    }
                }
                ForEach(ExpenseCategory.allCases) { category in
                    let items = store.expenses(in: category)
                    if !items.isEmpty {
                        Section(category.rawValue) {
                            ForEach(items) { expense in
                                HStack(spacing: 12) {
                                    Image(systemName: category.symbol)
                                        .foregroundStyle(.white)
                                        .frame(width: 30, height: 30)
                                        .background(category.tint, in: RoundedRectangle(cornerRadius: 7))
                                    Text(expense.title)
                                    Spacer()
                                    Text(expense.amount, format: .currency(code: "USD"))
                                        .foregroundStyle(.secondary)
                                }
                            }
                            .onDelete { offsets in
                                store.delete(category, at: offsets)
                            }
                        }
                    }
                }
            }
            .navigationTitle("Expenses")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Add", systemImage: "plus") {
                        showingAdd = true
                    }
                }
            }
            .sheet(isPresented: $showingAdd) {
                AddExpenseView { expense in
                    store.add(expense)
                }
            }
        }
    }
}

struct AddExpenseView: View {
    var onSave: (Expense) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var amount = 0.0
    @State private var category: ExpenseCategory = .food

    var body: some View {
        NavigationStack {
            Form {
                TextField("Title", text: $title)
                TextField("Amount", value: $amount, format: .number)
                Picker("Category", selection: $category) {
                    ForEach(ExpenseCategory.allCases) { category in
                        Label(category.rawValue, systemImage: category.symbol).tag(category)
                    }
                }
            }
            .navigationTitle("New Expense")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        onSave(Expense(title: title, amount: amount, category: category))
                        dismiss()
                    }
                    .disabled(title.isEmpty)
                }
            }
        }
    }
}

#Preview {
    ExpenseListView()
}
