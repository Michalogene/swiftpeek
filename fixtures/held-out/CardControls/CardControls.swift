import SwiftUI

// MARK: - Model

enum MerchantCategory: String, CaseIterable, Identifiable {
    case gambling = "Gambling"
    case alcohol = "Bars & liquor"
    case gaming = "In-game purchases"
    case travel = "Travel & airlines"
    case subscriptions = "Subscriptions"
    var id: String { rawValue }

    var symbol: String {
        switch self {
        case .gambling: "suit.club.fill"
        case .alcohol: "wineglass.fill"
        case .gaming: "gamecontroller.fill"
        case .travel: "airplane"
        case .subscriptions: "repeat"
        }
    }
}

struct CardSettings: Equatable {
    var isFrozen = false
    var onlinePayments = true
    var contactless = true
    var atmWithdrawals = true
    var international = false
    var monthlyLimit: Double = 2500
    var blocked: Set<MerchantCategory> = [.gambling]
    var notifyAbove: Double = 100
}

struct PaymentCard {
    let holder: String
    let last4: String
    let fullNumber: String
    let expiry: String
    let cvv: String
    let network: String
    var spentThisMonth: Double

    static let sample = PaymentCard(holder: "JORDAN ELLIS", last4: "4821", fullNumber: "5412 7534 9910 4821",
                                    expiry: "09/29", cvv: "317", network: "Debit", spentThisMonth: 1384.20)
}

@MainActor
@Observable
final class CardControlsModel {
    var card = PaymentCard.sample
    var settings = CardSettings()
    var isRevealed = false
    var isSaving = false
    var toast: String?

    private var hideTask: Task<Void, Never>?

    var limitUsage: Double { min(1, card.spentThisMonth / max(settings.monthlyLimit, 1)) }

    func toggleFreeze() {
        settings.isFrozen.toggle()
        if settings.isFrozen { isRevealed = false }
        toast = settings.isFrozen ? "Card frozen. New payments will be declined." : "Card unfrozen."
    }

    func reveal() {
        isRevealed = true
        hideTask?.cancel()
        hideTask = Task {
            try? await Task.sleep(for: .seconds(15))
            guard !Task.isCancelled else { return }
            isRevealed = false
        }
    }

    func persist() async {
        isSaving = true
        try? await Task.sleep(for: .milliseconds(600))
        isSaving = false
    }
}

// MARK: - Screen

struct CardControls: View {
    @State private var model = CardControlsModel()
    @State private var confirmReveal = false
    @State private var confirmReplace = false

    var body: some View {
        @Bindable var model = model
        NavigationStack {
            List {
                Section {
                    CardFace(card: model.card, isFrozen: model.settings.isFrozen, isRevealed: model.isRevealed)
                        .listRowInsets(EdgeInsets())
                        .listRowBackground(Color.clear)
                    HStack(spacing: 12) {
                        actionButton(model.settings.isFrozen ? "Unfreeze" : "Freeze",
                                     symbol: model.settings.isFrozen ? "flame.fill" : "snowflake",
                                     tint: .cyan) { withAnimation(.smooth) { model.toggleFreeze() } }
                        actionButton(model.isRevealed ? "Hide" : "Details",
                                     symbol: model.isRevealed ? "eye.slash" : "eye",
                                     tint: .indigo) {
                            if model.isRevealed { model.isRevealed = false } else { confirmReveal = true }
                        }
                        .disabled(model.settings.isFrozen)
                        actionButton("Replace", symbol: "arrow.triangle.2.circlepath", tint: .orange) { confirmReplace = true }
                    }
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets(top: 8, leading: 0, bottom: 8, trailing: 0))
                }

                Section {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text("Spent this month")
                            Spacer()
                            Text(model.card.spentThisMonth, format: .currency(code: "USD"))
                                .monospacedDigit()
                        }
                        ProgressView(value: model.limitUsage)
                            .tint(model.limitUsage > 0.9 ? Color.red : Color.accentColor)
                        Text("Limit \(model.settings.monthlyLimit.formatted(.currency(code: "USD").precision(.fractionLength(0))))")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Slider(value: $model.settings.monthlyLimit, in: 500...10_000, step: 250) {
                        Text("Monthly limit")
                    }
                    .accessibilityValue(model.settings.monthlyLimit.formatted(.currency(code: "USD")))
                } header: {
                    Text("Spending limit")
                }

                Section {
                    Toggle(isOn: $model.settings.onlinePayments) { Label("Online payments", systemImage: "globe") }
                    Toggle(isOn: $model.settings.contactless) { Label("Contactless", systemImage: "wave.3.right") }
                    Toggle(isOn: $model.settings.atmWithdrawals) { Label("ATM withdrawals", systemImage: "banknote") }
                    Toggle(isOn: $model.settings.international) { Label("Use abroad", systemImage: "airplane.departure") }
                } header: {
                    Text("Where it works")
                } footer: {
                    if model.settings.international {
                        Text("No foreign transaction fees. We'll still flag unusual activity.")
                    }
                }
                .disabled(model.settings.isFrozen)

                Section("Block merchant categories") {
                    ForEach(MerchantCategory.allCases) { category in
                        Toggle(isOn: Binding(
                            get: { model.settings.blocked.contains(category) },
                            set: { isOn in
                                if isOn { model.settings.blocked.insert(category) } else { model.settings.blocked.remove(category) }
                            }
                        )) {
                            Label(category.rawValue, systemImage: category.symbol)
                        }
                        .tint(.red)
                    }
                }
                .disabled(model.settings.isFrozen)

                Section("Notifications") {
                    Stepper(value: $model.settings.notifyAbove, in: 0...1000, step: 25) {
                        LabeledContent("Alert me above", value: model.settings.notifyAbove.formatted(.currency(code: "USD").precision(.fractionLength(0))))
                    }
                }
            }
            .navigationTitle("Card")
            .toolbar {
                if model.isSaving {
                    ProgressView()
                }
            }
            .task(id: model.settings) { await model.persist() }
            .confirmationDialog("Show card details?", isPresented: $confirmReveal, titleVisibility: .visible) {
                Button("Show for 15 seconds") { withAnimation { model.reveal() } }
            } message: {
                Text("Make sure no one is looking at your screen.")
            }
            .confirmationDialog("Replace this card?", isPresented: $confirmReplace, titleVisibility: .visible) {
                Button("Report lost or stolen", role: .destructive) { model.toast = "A new card is on its way. This one has been cancelled." }
                Button("Damaged card") { model.toast = "Replacement ordered. Keep using this card until it arrives." }
            }
            .overlay(alignment: .bottom) {
                if let toast = model.toast {
                    Text(toast)
                        .font(.subheadline)
                        .padding()
                        .frame(maxWidth: .infinity)
                        .background(.thinMaterial, in: RoundedRectangle(cornerRadius: 14))
                        .padding()
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                        .task(id: toast) {
                            try? await Task.sleep(for: .seconds(3))
                            withAnimation { model.toast = nil }
                        }
                        .accessibilityAddTraits(.updatesFrequently)
                }
            }
            .animation(.snappy, value: model.toast)
            .sensoryFeedback(.impact(weight: .medium), trigger: model.settings.isFrozen)
        }
    }

    private func actionButton(_ title: String, symbol: String, tint: Color, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 6) {
                Image(systemName: symbol).font(.title3)
                Text(title).font(.caption.weight(.medium))
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 12)
            .background(tint.opacity(0.15), in: RoundedRectangle(cornerRadius: 14))
            .foregroundStyle(tint)
        }
        .buttonStyle(.plain)
    }
}

// MARK: - Card face

struct CardFace: View {
    let card: PaymentCard
    let isFrozen: Bool
    let isRevealed: Bool

    var body: some View {
        ZStack(alignment: .topLeading) {
            RoundedRectangle(cornerRadius: 20)
                .fill(LinearGradient(colors: [Color(red: 0.1, green: 0.12, blue: 0.2), Color(red: 0.25, green: 0.2, blue: 0.45)],
                                     startPoint: .topLeading, endPoint: .bottomTrailing))
            Circle()
                .fill(.white.opacity(0.06))
                .frame(width: 260)
                .offset(x: 160, y: -90)
            VStack(alignment: .leading) {
                HStack {
                    Text("Meridian").font(.headline.italic())
                    Spacer()
                    Text(card.network).font(.subheadline.weight(.semibold))
                }
                Spacer()
                Image(systemName: "wave.3.right").font(.title3).opacity(0.8)
                Text(isRevealed ? card.fullNumber : "•••• •••• •••• \(card.last4)")
                    .font(.title3.monospaced().weight(.semibold))
                    .contentTransition(.numericText())
                HStack {
                    Text(card.holder).font(.caption.weight(.semibold))
                    Spacer()
                    Text("EXP \(card.expiry)").font(.caption.monospaced())
                    if isRevealed {
                        Text("CVV \(card.cvv)").font(.caption.monospaced())
                    }
                }
            }
            .foregroundStyle(.white)
            .padding(20)
        }
        .aspectRatio(1.586, contentMode: .fit)
        .clipShape(RoundedRectangle(cornerRadius: 20))
        .overlay {
            if isFrozen {
                RoundedRectangle(cornerRadius: 20)
                    .fill(.ultraThinMaterial)
                    .overlay {
                        Label("Frozen", systemImage: "snowflake")
                            .font(.title2.bold())
                            .foregroundStyle(.cyan)
                    }
                    .transition(.opacity)
            }
        }
        .shadow(color: .black.opacity(0.25), radius: 12, y: 8)
        .padding(.vertical, 8)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(isFrozen ? "Card ending \(card.last4), frozen" : "Card ending \(card.last4)")
        .privacySensitive()
    }
}

#Preview {
    CardControls()
}
