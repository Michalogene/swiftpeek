import SwiftUI

enum OnboardingPage: Int, CaseIterable, Identifiable {
    case welcome
    case focus
    case reminders
    case privacy

    var id: Int { rawValue }

    var title: String {
        switch self {
        case .welcome: "Welcome to Tidewater"
        case .focus: "Stay on what matters"
        case .reminders: "Gentle reminders"
        case .privacy: "Your data stays yours"
        }
    }

    var message: String {
        switch self {
        case .welcome: "Plan your week, track the work that moves you, and finish with a clear head."
        case .focus: "Pin up to three priorities each morning and see your progress at a glance."
        case .reminders: "Choose when Tidewater nudges you, from a single daily check-in to hourly pulses."
        case .privacy: "Everything is stored on your device. Sync is optional and end-to-end encrypted."
        }
    }

    var symbol: String {
        switch self {
        case .welcome: "water.waves"
        case .focus: "scope"
        case .reminders: "bell.badge.fill"
        case .privacy: "lock.shield.fill"
        }
    }

    var tint: Color {
        switch self {
        case .welcome: .teal
        case .focus: .indigo
        case .reminders: .orange
        case .privacy: .green
        }
    }
}

struct OnboardingFlow: View {
    var onFinish: () -> Void = {}

    @State private var current: OnboardingPage = .welcome
    @State private var notificationsEnabled = true
    @State private var name = ""

    var body: some View {
        VStack(spacing: 0) {
            topBar
            TabView(selection: $current) {
                ForEach(OnboardingPage.allCases) { page in
                    pageView(page)
                        .tag(page)
                }
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            pageIndicator
            actionButton
        }
        .padding(24)
        .background(
            LinearGradient(
                colors: [current.tint.opacity(0.25), Color(uiColor: .systemBackground)],
                startPoint: .top,
                endPoint: .center
            )
            .ignoresSafeArea()
        )
        .animation(.easeInOut(duration: 0.6), value: current)
    }

    private var topBar: some View {
        HStack {
            Button("Skip") {
                onFinish()
            }
            .opacity(current == .privacy ? 0 : 1)
            Spacer()
            Text("Tidewater")
                .font(.headline)
            Spacer()
            Color.clear.frame(width: 44)
        }
        .padding(.bottom, 8)
    }

    private func pageView(_ page: OnboardingPage) -> some View {
        VStack(spacing: 32) {
            Spacer()
            ZStack {
                Circle()
                    .fill(page.tint.opacity(0.15))
                    .frame(width: 220, height: 220)
                Image(systemName: page.symbol)
                    .font(.system(size: 88, weight: .medium))
                    .foregroundStyle(page.tint.gradient)
                    .symbolEffect(.bounce, value: current == page)
            }
            .phaseAnimator([false, true]) { content, phase in
                content.scaleEffect(phase ? 1.04 : 1.0)
            } animation: { _ in
                .easeInOut(duration: 2.4)
            }
            VStack(spacing: 12) {
                Text(page.title)
                    .font(.title.bold())
                    .multilineTextAlignment(.center)
                Text(page.message)
                    .font(.body)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            .padding(.horizontal)
            if page == .reminders {
                Toggle("Daily check-in at 8 a.m.", isOn: $notificationsEnabled)
                    .padding(.horizontal, 40)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
            if page == .welcome {
                TextField("What should we call you?", text: $name)
                    .textFieldStyle(.roundedBorder)
                    .padding(.horizontal, 40)
                    .submitLabel(.next)
                    .transition(.opacity)
            }
            Spacer()
        }
    }

    private var pageIndicator: some View {
        HStack(spacing: 8) {
            ForEach(OnboardingPage.allCases) { page in
                Capsule()
                    .fill(page == current ? page.tint : Color.secondary.opacity(0.3))
                    .frame(width: page == current ? 24 : 8, height: 8)
            }
        }
        .animation(.spring(duration: 0.4), value: current)
        .padding(.vertical, 20)
    }

    private var actionButton: some View {
        Button {
            advance()
        } label: {
            Text(current == .privacy ? "Get started" : "Continue")
                .font(.headline)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 16)
                .contentTransition(.interpolate)
        }
        .buttonStyle(.borderedProminent)
        .tint(current.tint)
        .controlSize(.large)
        .sensoryFeedback(.success, trigger: current == .privacy)
    }

    private func advance() {
        if let next = OnboardingPage(rawValue: current.rawValue + 1) {
            withAnimation(.smooth(duration: 0.55)) {
                current = next
            }
        } else {
            onFinish()
        }
    }
}

#Preview {
    OnboardingFlow()
}

#Preview("Dark") {
    OnboardingFlow()
        .preferredColorScheme(.dark)
}
