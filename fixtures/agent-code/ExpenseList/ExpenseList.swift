import SwiftUI
import SwiftData

enum ExpenseCategory: String, Codable, CaseIterable, Identifiable {
    case food, transport, housing, entertainment, health, shopping

    var id: String { rawValue }

    var symbol: String {
        switch self {
        case .food: "fork.knife"
        case .transport: "tram.fill"
        case .housing: "house.fill"
        case .entertainment: "popcorn.fill"
        case .health: "cross.case.fill"
        case .shopping: "bag.fill"
        }
    }

    var tint: Color {
        switch self {
        case .food: .orange
        case .transport: .blue
        case .housing: .brown
        case .entertainment: .purple
        case .health: .red
        case .shopping: .pink
        }
    }
}

@Model
final class Expense {
    var title: String
    var amount: Decimal
    var date: Date
    var category: ExpenseCategory
    var note: String

    init(title: String, amount: Decimal, date: Date, category: ExpenseCategory, note: String = "") {
        self.title = title
        self.amount = amount
        self.date = date
        self.category = category
        self.note = note
    }

    static func samples(calendar: Calendar = .current) -> [Expense] {
        let now = Date.now
        func daysAgo(_ n: Int) -> Date {
            calendar.date(byAdding: .day, value: -n, to: now) ?? now
        }
        return [
            Expense(title: "Blue Bottle Coffee", amount: 5.75, date: daysAgo(0), category: .food),
            Expense(title: "Metro Card Top-up", amount: 33.00, date: daysAgo(1), category: .transport),
            Expense(title: "Whole Foods", amount: 128.40, date: daysAgo(2), category: .food, note: "Weekly groceries"),
            Expense(title: "Netflix", amount: 15.49, date: daysAgo(3), category: .entertainment),
            Expense(title: "Pharmacy", amount: 22.10, date: daysAgo(5), category: .health),
            Expense(title: "Rent share", amount: 850.00, date: daysAgo(8), category: .housing),
            Expense(title: "Uniqlo", amount: 64.90, date: daysAgo(9), category: .shopping, note: "Winter layers"),
            Expense(title: "Uber to airport", amount: 46.25, date: daysAgo(12), category: .transport)
        ]
    }
}

struct MonthGroup: Identifiable {
    let start: Date
    let expenses: [Expense]

    var id: Date { start }

    var total: Decimal {
        expenses.reduce(0) { $0 + $1.amount }
    }
}

struct ExpenseList: View {
    @Environment(\.modelContext) private var context
    @Query(sort: \Expense.date, order: .reverse) private var expenses: [Expense]
    @State private var showingAdd = false
    @State private var searchText = ""
    @State private var categoryFilter: ExpenseCategory?

    private var filtered: [Expense] {
        expenses.filter { expense in
            let matchesText = searchText.isEmpty || expense.title.localizedCaseInsensitiveContains(searchText)
            let matchesCategory = categoryFilter == nil || expense.category == categoryFilter
            return matchesText && matchesCategory
        }
    }

    private var groups: [MonthGroup] {
        let calendar = Calendar.current
        let buckets = Dictionary(grouping: filtered) { expense in
            calendar.dateInterval(of: .month, for: expense.date)?.start ?? expense.date
        }
        return buckets
            .map { MonthGroup(start: $0.key, expenses: $0.value) }
            .sorted { $0.start > $1.start }
    }

    private var total: Decimal {
        filtered.reduce(0) { $0 + $1.amount }
    }

    var body: some View {
        NavigationStack {
            Group {
                if expenses.isEmpty {
                    ContentUnavailableView(
                        "No expenses yet",
                        systemImage: "creditcard",
                        description: Text("Tap + to log your first purchase.")
                    )
                } else {
                    List {
                        Section {
                            filterRow
                        }
                        ForEach(groups) { group in
                            Section {
                                ForEach(group.expenses) { expense in
                                    ExpenseRow(expense: expense)
                                }
                                .onDelete { offsets in
                                    delete(offsets, in: group)
                                }
                            } header: {
                                HStack {
                                    Text(group.start, format: .dateTime.month(.wide).year())
                                    Spacer()
                                    Text(group.total, format: .currency(code: "USD"))
                                }
                            }
                        }
                    }
                    .searchable(text: $searchText, prompt: "Search expenses")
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
                AddExpenseSheet()
                    .presentationDetents([.medium, .large])
            }
            .safeAreaInset(edge: .bottom) {
                totalBar
            }
        }
    }

    private var filterRow: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                filterChip(nil, title: "All")
                ForEach(ExpenseCategory.allCases) { category in
                    filterChip(category, title: category.rawValue.capitalized)
                }
            }
            .padding(.horizontal)
        }
        .listRowInsets(EdgeInsets())
        .listRowBackground(Color.clear)
    }

    private func filterChip(_ category: ExpenseCategory?, title: String) -> some View {
        let selected = categoryFilter == category
        return Button {
            withAnimation(.snappy) {
                categoryFilter = category
            }
        } label: {
            Label(title, systemImage: category?.symbol ?? "square.grid.2x2")
                .font(.subheadline.weight(.medium))
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(selected ? Color.accentColor : Color(uiColor: .tertiarySystemFill), in: Capsule())
                .foregroundStyle(selected ? Color.white : Color.primary)
        }
        .buttonStyle(.plain)
    }

    private var totalBar: some View {
        HStack {
            Text("\(filtered.count) items")
                .foregroundStyle(.secondary)
            Spacer()
            Text(total, format: .currency(code: "USD"))
                .font(.headline.monospacedDigit())
                .contentTransition(.numericText())
        }
        .padding()
        .background(.bar)
    }

    private func delete(_ offsets: IndexSet, in group: MonthGroup) {
        for index in offsets {
            context.delete(group.expenses[index])
        }
    }
}

private struct ExpenseRow: View {
    let expense: Expense

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: expense.category.symbol)
                .foregroundStyle(.white)
                .frame(width: 36, height: 36)
                .background(expense.category.tint.gradient, in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(expense.title)
                    .font(.body.weight(.medium))
                Text(expense.date, format: .dateTime.day().month(.abbreviated))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Text(expense.amount, format: .currency(code: "USD"))
                .font(.body.monospacedDigit())
        }
    }
}

struct AddExpenseSheet: View {
    @Environment(\.modelContext) private var context
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var amountText = ""
    @State private var date = Date.now
    @State private var category: ExpenseCategory = .food
    @State private var note = ""

    private var amount: Decimal? {
        Decimal(string: amountText.replacingOccurrences(of: ",", with: "."))
    }

    private var canSave: Bool {
        !title.trimmingCharacters(in: .whitespaces).isEmpty && (amount ?? 0) > 0
    }

    var body: some View {
        NavigationStack {
            Form {
                Section("Details") {
                    TextField("Title", text: $title)
                    TextField("Amount", text: $amountText)
                        .keyboardType(.decimalPad)
                    DatePicker("Date", selection: $date, displayedComponents: .date)
                    Picker("Category", selection: $category) {
                        ForEach(ExpenseCategory.allCases) { option in
                            Label(option.rawValue.capitalized, systemImage: option.symbol)
                                .tag(option)
                        }
                    }
                }
                Section("Note") {
                    TextField("Optional", text: $note, axis: .vertical)
                        .lineLimit(2...4)
                }
            }
            .navigationTitle("New Expense")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") {
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save", action: save)
                        .disabled(!canSave)
                }
            }
        }
    }

    private func save() {
        guard let amount, canSave else { return }
        let expense = Expense(
            title: title.trimmingCharacters(in: .whitespaces),
            amount: amount,
            date: date,
            category: category,
            note: note
        )
        context.insert(expense)
        dismiss()
    }
}

#Preview("Expenses") {
    let container = try! ModelContainer(
        for: Expense.self,
        configurations: ModelConfiguration(isStoredInMemoryOnly: true)
    )
    Expense.samples().forEach { container.mainContext.insert($0) }
    return ExpenseList()
        .modelContainer(container)
}

#Preview("Add") {
    AddExpenseSheet()
        .modelContainer(for: Expense.self, inMemory: true)
}
