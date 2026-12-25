import SwiftUI

struct BankTransaction: Identifiable {
    enum Category: String {
        case groceries, transport, salary, dining, subscription

        var symbol: String {
            switch self {
            case .groceries: return "cart.fill"
            case .transport: return "tram.fill"
            case .salary: return "banknote.fill"
            case .dining: return "fork.knife"
            case .subscription: return "play.rectangle.fill"
            }
        }

        var color: Color {
            switch self {
            case .groceries: return .green
            case .transport: return .blue
            case .salary: return .mint
            case .dining: return .orange
            case .subscription: return .red
            }
        }
    }

    let id = UUID()
    let merchant: String
    let amount: Decimal
    let date: Date
    let category: Category
    var isPending = false
}

@MainActor
final class AccountStore: ObservableObject {
    @Published var transactions: [BankTransaction] = []
    @Published var isBalanceHidden = false

    var balance: Decimal { transactions.map(\.amount).reduce(4_210.55, +) }

    var sections: [(day: Date, items: [BankTransaction])] {
        Dictionary(grouping: transactions) { Calendar.current.startOfDay(for: $0.date) }
            .sorted { $0.key > $1.key }
            .map { (day: $0.key, items: $0.value.sorted { $0.date > $1.date }) }
    }

    init() {
        let now = Date.now
        func ago(_ days: Int, _ hours: Int = 0) -> Date {
            Calendar.current.date(byAdding: DateComponents(day: -days, hour: -hours), to: now) ?? now
        }
        transactions = [
            BankTransaction(merchant: "Whole Foods Market", amount: -64.32, date: ago(0, 1), category: .groceries, isPending: true),
            BankTransaction(merchant: "Metro", amount: -2.90, date: ago(0, 3), category: .transport),
            BankTransaction(merchant: "Acme Inc.", amount: 3_250, date: ago(1), category: .salary),
            BankTransaction(merchant: "Netflix", amount: -15.49, date: ago(1, 2), category: .subscription),
            BankTransaction(merchant: "Trattoria Da Enzo", amount: -48.00, date: ago(3), category: .dining),
        ]
    }
}

struct BankingHomeView: View {
    @StateObject private var store = AccountStore()
    @State private var showTransfer = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    VStack(spacing: 20) {
                        BankCard(balance: store.balance, isHidden: store.isBalanceHidden)
                            .onTapGesture { store.isBalanceHidden.toggle() }
                        quickActions
                    }
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
                }

                ForEach(store.sections, id: \.day) { section in
                    Section {
                        ForEach(section.items) { transaction in
                            TransactionRow(transaction: transaction)
                                .swipeActions(edge: .trailing) {
                                    Button("Dispute", systemImage: "exclamationmark.bubble") {}
                                        .tint(.orange)
                                }
                        }
                    } header: {
                        Text(title(for: section.day))
                    }
                }
            }
            .listStyle(.insetGrouped)
            .listSectionSpacing(.compact)
            .navigationTitle("Accounts")
            .refreshable { try? await Task.sleep(for: .seconds(1)) }
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button { } label: { Image(systemName: "magnifyingglass") }
                    Button { } label: {
                        Image(systemName: "bell")
                            .overlay(alignment: .topTrailing) {
                                Circle().fill(.red).frame(width: 8, height: 8).offset(x: 2, y: -2)
                            }
                    }
                }
            }
            .sheet(isPresented: $showTransfer) {
                Text("Transfer").presentationDetents([.medium])
            }
        }
    }

    private func title(for day: Date) -> String {
        if Calendar.current.isDateInToday(day) { return "Today" }
        if Calendar.current.isDateInYesterday(day) { return "Yesterday" }
        return day.formatted(.dateTime.weekday(.wide).day().month())
    }

    private var quickActions: some View {
        HStack {
            ForEach(["Send": "arrow.up.right", "Request": "arrow.down.left", "Top up": "plus", "More": "ellipsis"].sorted(by: { $0.key < $1.key }), id: \.key) { name, symbol in
                Button {
                    showTransfer = true
                } label: {
                    VStack(spacing: 8) {
                        Image(systemName: symbol)
                            .font(.headline)
                            .frame(width: 52, height: 52)
                            .background(.tint.opacity(0.12), in: .circle)
                        Text(name).font(.caption).foregroundStyle(.primary)
                    }
                }
                .buttonStyle(.borderless)
                .frame(maxWidth: .infinity)
            }
        }
    }
}

struct BankCard: View {
    let balance: Decimal
    let isHidden: Bool

    var body: some View {
        VStack(alignment: .leading) {
            HStack {
                Text("nova").font(.title2.weight(.heavy)).italic()
                Spacer()
                Image(systemName: "wave.3.right")
            }
            Spacer()
            Text("Balance").font(.caption).opacity(0.8)
            Text(balance, format: .currency(code: "USD"))
                .font(.system(size: 34, weight: .bold, design: .rounded))
                .blur(radius: isHidden ? 12 : 0)
            Spacer()
            HStack {
                Text("•••• 4821").monospaced()
                Spacer()
                Text("09/28")
            }
            .font(.footnote)
        }
        .foregroundStyle(.white)
        .padding(22)
        .frame(height: 200)
        .background {
            ZStack {
                LinearGradient(colors: [.indigo, .purple, .pink], startPoint: .topLeading, endPoint: .bottomTrailing)
                Circle().fill(.white.opacity(0.12)).frame(width: 220).offset(x: 140, y: -80)
                Circle().fill(.white.opacity(0.08)).frame(width: 260).offset(x: -120, y: 110)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
        .shadow(color: .purple.opacity(0.35), radius: 16, y: 8)
    }
}

struct TransactionRow: View {
    let transaction: BankTransaction

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: transaction.category.symbol)
                .foregroundStyle(.white)
                .frame(width: 38, height: 38)
                .background(transaction.category.color.gradient, in: .rect(cornerRadius: 10))
            VStack(alignment: .leading, spacing: 2) {
                Text(transaction.merchant).fontWeight(.medium)
                HStack(spacing: 4) {
                    Text(transaction.date, style: .time)
                    if transaction.isPending {
                        Text("· Pending").italic()
                    }
                }
                .font(.caption)
                .foregroundStyle(.secondary)
            }
            Spacer()
            Text(transaction.amount, format: .currency(code: "USD").sign(strategy: .always()))
                .foregroundStyle(transaction.amount > 0 ? .green : .primary)
                .monospacedDigit()
        }
        .accessibilityElement(children: .combine)
    }
}

#Preview {
    BankingHomeView()
}
