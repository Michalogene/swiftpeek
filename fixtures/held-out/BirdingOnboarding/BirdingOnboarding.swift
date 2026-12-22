import SwiftUI

// MARK: - Model

struct OnboardingPage: Identifiable {
    let id: Int
    let symbol: String
    let title: String
    let message: String
    let colors: [Color]
}

enum BirdingInterest: String, CaseIterable, Identifiable {
    case backyard = "Backyard feeders"
    case shorebirds = "Shorebirds"
    case raptors = "Raptors"
    case songbirds = "Songbirds"
    case waterfowl = "Waterfowl"
    case migration = "Migration tracking"
    case photography = "Bird photography"
    case sound = "Birdsong ID"
    var id: String { rawValue }
}

enum SkillLevel: String, CaseIterable, Identifiable {
    case beginner = "Just starting"
    case casual = "Casual spotter"
    case expert = "Seasoned lister"
    var id: String { rawValue }
}

private let pages: [OnboardingPage] = [
    OnboardingPage(id: 0, symbol: "binoculars.fill", title: "Welcome to Fieldmark",
                   message: "Log every sighting, from the robin on your fence to a rare vagrant on the coast.",
                   colors: [.teal, .green]),
    OnboardingPage(id: 1, symbol: "waveform.and.mic", title: "Identify by song",
                   message: "Hold up your phone and Fieldmark suggests likely species from what it hears — even offline.",
                   colors: [.indigo, .purple]),
    OnboardingPage(id: 2, symbol: "map.fill", title: "Find local hotspots",
                   message: "See what others have reported nearby this week and plan your next morning walk.",
                   colors: [.orange, .pink])
]

// MARK: - Screen

struct BirdingOnboarding: View {
    @State private var selection = 0
    @State private var interests: Set<BirdingInterest> = [.backyard]
    @State private var skill: SkillLevel = .casual
    @AppStorage("fieldmark.onboardingComplete") private var completed = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var pageCount: Int { pages.count + 1 }
    private var isLast: Bool { selection == pageCount - 1 }

    var body: some View {
        if completed {
            finishedView
        } else {
            ZStack {
                background
                VStack(spacing: 0) {
                    HStack {
                        Spacer()
                        if !isLast {
                            Button("Skip") { withAnimation { selection = pageCount - 1 } }
                                .foregroundStyle(.white)
                                .padding()
                        }
                    }
                    .frame(height: 50)

                    TabView(selection: $selection) {
                        ForEach(pages) { page in
                            IntroPageView(page: page, isActive: selection == page.id)
                                .tag(page.id)
                        }
                        PreferencesPage(interests: $interests, skill: $skill)
                            .tag(pages.count)
                    }
                    .tabViewStyle(.page(indexDisplayMode: .never))

                    PageDots(count: pageCount, current: selection)
                        .padding(.bottom, 16)

                    Button {
                        if isLast {
                            withAnimation { completed = true }
                        } else {
                            withAnimation { selection += 1 }
                        }
                    } label: {
                        Text(isLast ? "Start birding" : "Continue")
                            .font(.headline)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(.white)
                    .foregroundStyle(.black)
                    .controlSize(.large)
                    .disabled(isLast && interests.isEmpty)
                    .padding(.horizontal, 24)
                    .padding(.bottom, 24)
                }
            }
            .animation(reduceMotion ? nil : .easeInOut(duration: 0.5), value: selection)
        }
    }

    private var background: some View {
        let colors = selection < pages.count ? pages[selection].colors : [Color.blue, Color.teal]
        return LinearGradient(colors: colors.map { $0.opacity(0.95) } + [.black.opacity(0.85)],
                              startPoint: .topLeading, endPoint: .bottom)
            .ignoresSafeArea()
    }

    private var finishedView: some View {
        ContentUnavailableView {
            Label("You're all set", systemImage: "bird.fill")
        } description: {
            Text("We'll tailor your feed to \(interests.count) interest\(interests.count == 1 ? "" : "s").")
        } actions: {
            Button("Replay onboarding") {
                selection = 0
                completed = false
            }
        }
    }
}

// MARK: - Pages

struct IntroPageView: View {
    let page: OnboardingPage
    let isActive: Bool

    var body: some View {
        VStack(spacing: 28) {
            Spacer()
            ZStack {
                Circle()
                    .fill(.white.opacity(0.15))
                    .frame(width: 220, height: 220)
                Circle()
                    .strokeBorder(.white.opacity(0.35), lineWidth: 1)
                    .frame(width: 270, height: 270)
                Image(systemName: page.symbol)
                    .font(.system(size: 84, weight: .semibold))
                    .foregroundStyle(.white)
                    .symbolEffect(.bounce, value: isActive)
            }
            .accessibilityHidden(true)
            VStack(spacing: 12) {
                Text(page.title)
                    .font(.largeTitle.bold())
                    .multilineTextAlignment(.center)
                Text(page.message)
                    .font(.body)
                    .multilineTextAlignment(.center)
                    .opacity(0.9)
            }
            .foregroundStyle(.white)
            .padding(.horizontal, 32)
            Spacer()
        }
    }
}

struct PreferencesPage: View {
    @Binding var interests: Set<BirdingInterest>
    @Binding var skill: SkillLevel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Make it yours")
                        .font(.largeTitle.bold())
                    Text("Pick what you'd like to see more of. You can change this anytime in Settings.")
                        .opacity(0.9)
                }

                VStack(alignment: .leading, spacing: 10) {
                    Text("Interests").font(.headline)
                    FlowLayout(spacing: 8) {
                        ForEach(BirdingInterest.allCases) { interest in
                            let on = interests.contains(interest)
                            Button {
                                if on { interests.remove(interest) } else { interests.insert(interest) }
                            } label: {
                                Label(interest.rawValue, systemImage: on ? "checkmark" : "plus")
                                    .font(.subheadline.weight(.medium))
                                    .padding(.horizontal, 12)
                                    .padding(.vertical, 8)
                                    .background(on ? AnyShapeStyle(.white) : AnyShapeStyle(.white.opacity(0.15)), in: Capsule())
                                    .foregroundStyle(on ? Color.black : Color.white)
                            }
                            .buttonStyle(.plain)
                            .accessibilityAddTraits(on ? .isSelected : [])
                        }
                    }
                }

                VStack(alignment: .leading, spacing: 10) {
                    Text("Experience").font(.headline)
                    ForEach(SkillLevel.allCases) { level in
                        Button { skill = level } label: {
                            HStack {
                                Text(level.rawValue)
                                Spacer()
                                Image(systemName: skill == level ? "largecircle.fill.circle" : "circle")
                            }
                            .padding()
                            .background(.white.opacity(skill == level ? 0.25 : 0.1), in: RoundedRectangle(cornerRadius: 12))
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(skill == level ? .isSelected : [])
                    }
                }
            }
            .foregroundStyle(.white)
            .padding(24)
        }
        .scrollIndicators(.hidden)
    }
}

struct PageDots: View {
    let count: Int
    let current: Int

    var body: some View {
        HStack(spacing: 8) {
            ForEach(0..<count, id: \.self) { i in
                Capsule()
                    .fill(.white.opacity(i == current ? 1 : 0.4))
                    .frame(width: i == current ? 22 : 8, height: 8)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Page \(current + 1) of \(count)")
    }
}

/// Wrapping layout for chips.
struct FlowLayout: Layout {
    var spacing: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(width: proposal.width ?? .infinity, subviews: subviews)
        let height = rows.last.map { $0.y + $0.height } ?? 0
        let width = rows.map(\.width).max() ?? 0
        return CGSize(width: proposal.width ?? width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let rows = arrange(width: bounds.width, subviews: subviews)
        for row in rows {
            var x = bounds.minX
            for index in row.indices {
                let size = subviews[index].sizeThatFits(.unspecified)
                subviews[index].place(at: CGPoint(x: x, y: bounds.minY + row.y), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
        }
    }

    private struct Row { var indices: [Int] = []; var y: CGFloat = 0; var width: CGFloat = 0; var height: CGFloat = 0 }

    private func arrange(width: CGFloat, subviews: Subviews) -> [Row] {
        var rows: [Row] = [Row()]
        for index in subviews.indices {
            let size = subviews[index].sizeThatFits(.unspecified)
            if !rows[rows.count - 1].indices.isEmpty && rows[rows.count - 1].width + spacing + size.width > width {
                let last = rows[rows.count - 1]
                rows.append(Row(y: last.y + last.height + spacing))
            }
            let gap: CGFloat = rows[rows.count - 1].indices.isEmpty ? 0 : spacing
            rows[rows.count - 1].indices.append(index)
            rows[rows.count - 1].width += gap + size.width
            rows[rows.count - 1].height = max(rows[rows.count - 1].height, size.height)
        }
        return rows
    }
}

#Preview {
    BirdingOnboarding()
}
