import SwiftUI

// MARK: - Model

struct SubscriptionPlan: Identifiable, Hashable {
    enum Period { case month, year, lifetime }
    let id: String
    let name: String
    let price: Decimal
    let period: Period
    let trialDays: Int
    let badge: String?

    var priceText: String { price.formatted(.currency(code: "USD")) }

    var cadence: String {
        switch period {
        case .month: "per month"
        case .year: "per year"
        case .lifetime: "one-time purchase"
        }
    }

    var monthlyEquivalent: String? {
        guard period == .year else { return nil }
        return (price / 12).formatted(.currency(code: "USD").precision(.fractionLength(2))) + "/mo"
    }

    static let all: [SubscriptionPlan] = [
        SubscriptionPlan(id: "lumen.pro.yearly", name: "Annual", price: 39.99, period: .year, trialDays: 7, badge: "Save 58%"),
        SubscriptionPlan(id: "lumen.pro.monthly", name: "Monthly", price: 7.99, period: .month, trialDays: 0, badge: nil),
        SubscriptionPlan(id: "lumen.pro.lifetime", name: "Lifetime", price: 119.99, period: .lifetime, trialDays: 0, badge: nil)
    ]
}

struct ProFeature: Identifiable {
    var id: String { title }
    let symbol: String
    let title: String
    let detail: String
}

private let features: [ProFeature] = [
    ProFeature(symbol: "camera.aperture", title: "RAW editing", detail: "Full-depth ProRAW and DNG adjustments"),
    ProFeature(symbol: "wand.and.stars", title: "Smart masks", detail: "Select sky, subject or background in one tap"),
    ProFeature(symbol: "square.stack.3d.up", title: "Batch presets", detail: "Apply a look to hundreds of photos at once"),
    ProFeature(symbol: "icloud", title: "Sync everywhere", detail: "Edits follow you to iPad and Mac")
]

enum PurchaseState: Equatable {
    case idle, purchasing, purchased, failed(String)
}

// MARK: - Screen

struct ProPaywall: View {
    @State private var selectedPlan: SubscriptionPlan = SubscriptionPlan.all[0]
    @State private var state: PurchaseState = .idle
    @State private var animate = false
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .topTrailing) {
            meshBackground
            ScrollView {
                VStack(spacing: 28) {
                    header
                    featureList
                    planPicker
                }
                .padding(.horizontal, 20)
                .padding(.top, 56)
                .padding(.bottom, 24)
            }
            .scrollIndicators(.hidden)
            .safeAreaInset(edge: .bottom) { purchaseBar }

            Button { dismiss() } label: {
                Image(systemName: "xmark")
                    .font(.footnote.bold())
                    .padding(10)
                    .background(.ultraThinMaterial, in: Circle())
            }
            .foregroundStyle(.white)
            .padding()
            .accessibilityLabel("Close")
        }
        .preferredColorScheme(.dark)
        .sensoryFeedback(.success, trigger: state == .purchased)
        .sensoryFeedback(.selection, trigger: selectedPlan)
        .alert("Purchase failed", isPresented: Binding(
            get: { isFailed },
            set: { if !$0 { state = .idle } }
        )) {
            Button("OK", role: .cancel) {}
        } message: {
            if case .failed(let reason) = state { Text(reason) }
        }
        .onAppear {
            guard !reduceMotion else { return }
            withAnimation(.easeInOut(duration: 6).repeatForever(autoreverses: true)) { animate = true }
        }
    }

    private var isFailed: Bool {
        if case .failed = state { return true }
        return false
    }

    private var meshBackground: some View {
        let cx: Float = animate ? 0.7 : 0.3
        let cy: Float = animate ? 0.35 : 0.6
        let points: [SIMD2<Float>] = [
            SIMD2(0, 0), SIMD2(0.5, 0), SIMD2(1, 0),
            SIMD2(0, 0.5), SIMD2(cx, cy), SIMD2(1, 0.5),
            SIMD2(0, 1), SIMD2(0.5, 1), SIMD2(1, 1)
        ]
        let colors: [Color] = [
            .black, .indigo, .purple,
            .blue, .pink, .indigo,
            .black, .black, .black
        ]
        return MeshGradient(width: 3, height: 3, points: points, colors: colors)
        .ignoresSafeArea()
        .overlay(LinearGradient(colors: [.clear, .black.opacity(0.85)], startPoint: .center, endPoint: .bottom).ignoresSafeArea())
    }

    private var header: some View {
        VStack(spacing: 12) {
            Image(systemName: "camera.filters")
                .font(.system(size: 56))
                .foregroundStyle(.white)
                .symbolEffect(.pulse, options: .repeating, isActive: !reduceMotion)
                .accessibilityHidden(true)
            Text("Lumen Pro")
                .font(.system(.largeTitle, design: .serif).bold())
            Text("Every tool a photographer needs, without limits.")
                .font(.subheadline)
                .foregroundStyle(.white.opacity(0.75))
                .multilineTextAlignment(.center)
        }
        .foregroundStyle(.white)
    }

    private var featureList: some View {
        VStack(alignment: .leading, spacing: 16) {
            ForEach(features) { feature in
                HStack(alignment: .top, spacing: 14) {
                    Image(systemName: feature.symbol)
                        .font(.title3)
                        .foregroundStyle(.pink)
                        .frame(width: 30)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(feature.title).font(.headline)
                        Text(feature.detail).font(.subheadline).foregroundStyle(.white.opacity(0.7))
                    }
                }
                .accessibilityElement(children: .combine)
            }
        }
        .foregroundStyle(.white)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(20)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 22))
    }

    private var planPicker: some View {
        VStack(spacing: 12) {
            ForEach(SubscriptionPlan.all) { plan in
                PlanRow(plan: plan, isSelected: plan == selectedPlan)
                    .onTapGesture { withAnimation(.snappy) { selectedPlan = plan } }
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAddTraits(plan == selectedPlan ? .isSelected : [])
            }
        }
    }

    private var purchaseBar: some View {
        VStack(spacing: 10) {
            Button {
                Task { await purchase() }
            } label: {
                ZStack {
                    if state == .purchasing {
                        ProgressView().tint(.black)
                    } else if state == .purchased {
                        Label("You're Pro", systemImage: "checkmark.seal.fill")
                    } else {
                        Text(selectedPlan.trialDays > 0 ? "Start \(selectedPlan.trialDays)-day free trial" : "Continue")
                    }
                }
                .font(.headline)
                .frame(maxWidth: .infinity)
                .frame(height: 52)
                .background(.white, in: Capsule())
                .foregroundStyle(.black)
            }
            .disabled(state == .purchasing || state == .purchased)

            Text(selectedPlan.trialDays > 0
                 ? "Free for \(selectedPlan.trialDays) days, then \(selectedPlan.priceText) \(selectedPlan.cadence). Cancel anytime."
                 : "\(selectedPlan.priceText) \(selectedPlan.cadence).")
                .font(.caption)
                .foregroundStyle(.white.opacity(0.7))
                .multilineTextAlignment(.center)

            HStack(spacing: 18) {
                Button("Restore") { Task { await restore() } }
                Link("Terms", destination: URL(string: "https://www.apple.com/legal/internet-services/itunes/dev/stdeula/")!)
                Link("Privacy", destination: URL(string: "https://www.apple.com/legal/privacy/")!)
            }
            .font(.caption.weight(.medium))
            .foregroundStyle(.white.opacity(0.85))
        }
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .background(.black.opacity(0.6))
    }

    private func purchase() async {
        state = .purchasing
        try? await Task.sleep(for: .seconds(1.5))
        state = .purchased
    }

    private func restore() async {
        state = .purchasing
        try? await Task.sleep(for: .seconds(1))
        state = .failed("No previous purchases were found for this Apple Account.")
    }
}

struct PlanRow: View {
    let plan: SubscriptionPlan
    let isSelected: Bool

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                .font(.title2)
                .foregroundStyle(isSelected ? Color.pink : Color.white.opacity(0.5))
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(plan.name).font(.headline)
                    if let badge = plan.badge {
                        Text(badge)
                            .font(.caption2.bold())
                            .padding(.horizontal, 8)
                            .padding(.vertical, 3)
                            .background(.pink, in: Capsule())
                    }
                }
                if let monthly = plan.monthlyEquivalent {
                    Text(monthly).font(.caption).foregroundStyle(.white.opacity(0.7))
                }
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 2) {
                Text(plan.priceText).font(.headline.monospacedDigit())
                Text(plan.cadence).font(.caption2).foregroundStyle(.white.opacity(0.7))
            }
        }
        .foregroundStyle(.white)
        .padding(16)
        .background(.white.opacity(isSelected ? 0.14 : 0.06), in: RoundedRectangle(cornerRadius: 18))
        .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(isSelected ? Color.pink : Color.white.opacity(0.15), lineWidth: isSelected ? 2 : 1))
        .contentShape(RoundedRectangle(cornerRadius: 18))
        .accessibilityElement(children: .combine)
    }
}

#Preview {
    ProPaywall()
}
