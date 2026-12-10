import SwiftUI

struct OnboardingPage: Identifiable {
    let id: Int
    let symbol: String
    let title: String
    let detail: String
    let tint: Color
}

struct OnboardingView: View {
    private let pages = [
        OnboardingPage(id: 0, symbol: "sparkles", title: "Welcome", detail: "Track habits without the guilt.", tint: .purple),
        OnboardingPage(id: 1, symbol: "bell.badge", title: "Gentle Reminders", detail: "Nudges at the times that suit you.", tint: .orange),
        OnboardingPage(id: 2, symbol: "chart.line.uptrend.xyaxis", title: "See Progress", detail: "Weekly summaries show how far you've come.", tint: .green),
    ]

    @State private var current = 0
    var onFinish: () -> Void = {}

    var body: some View {
        VStack {
            HStack {
                Spacer()
                Button("Skip", action: onFinish)
                    .opacity(current == pages.count - 1 ? 0 : 1)
            }
            .padding(.horizontal)

            TabView(selection: $current) {
                ForEach(pages) { page in
                    VStack(spacing: 20) {
                        Image(systemName: page.symbol)
                            .font(.system(size: 80))
                            .foregroundStyle(page.tint)
                            .frame(height: 120)
                        Text(page.title)
                            .font(.title.bold())
                        Text(page.detail)
                            .font(.body)
                            .multilineTextAlignment(.center)
                            .foregroundStyle(.secondary)
                            .padding(.horizontal, 40)
                    }
                    .tag(page.id)
                }
            }
            .tabViewStyle(.page)
            .indexViewStyle(.page(backgroundDisplayMode: .always))

            Button {
                if current < pages.count - 1 {
                    withAnimation {
                        current += 1
                    }
                } else {
                    onFinish()
                }
            } label: {
                Text(current < pages.count - 1 ? "Continue" : "Get Started")
                    .font(.headline)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 6)
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.large)
            .padding()
        }
    }
}

#Preview {
    OnboardingView()
}
