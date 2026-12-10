import SwiftUI

struct CardModifier: ViewModifier {
    var cornerRadius: CGFloat = 16

    func body(content: Content) -> some View {
        content
            .padding()
            .background(.background, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            .shadow(color: .black.opacity(0.08), radius: 8, y: 4)
    }
}

extension View {
    func card(cornerRadius: CGFloat = 16) -> some View {
        modifier(CardModifier(cornerRadius: cornerRadius))
    }
}

struct PillButtonStyle: ButtonStyle {
    var color: Color = .accentColor

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.subheadline.weight(.semibold))
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(color.opacity(configuration.isPressed ? 0.7 : 1), in: Capsule())
            .foregroundStyle(.white)
            .scaleEffect(configuration.isPressed ? 0.96 : 1)
    }
}

extension ButtonStyle where Self == PillButtonStyle {
    static var pill: PillButtonStyle { PillButtonStyle() }
}

struct SectionCard<Content: View>: View {
    let title: String
    let systemImage: String
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label(title, systemImage: systemImage)
                .font(.headline)
            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .card()
    }
}

struct StatBadge: View {
    let value: Int
    let label: String
    var tint: Color = .blue

    var body: some View {
        VStack {
            Text(value, format: .number)
                .font(.title.bold())
                .foregroundStyle(tint)
            Text(label)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
    }
}

struct ComponentsGallery: View {
    @State private var taps = 0

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                SectionCard(title: "This week", systemImage: "calendar") {
                    HStack {
                        StatBadge(value: 12_480, label: "Steps")
                        StatBadge(value: 7, label: "Workouts", tint: .orange)
                        StatBadge(value: 42, label: "Minutes", tint: .green)
                    }
                }

                SectionCard(title: "Actions", systemImage: "hand.tap") {
                    HStack {
                        Button("Tapped \(taps)×") { taps += 1 }
                            .buttonStyle(.pill)
                        Button("Reset") { taps = 0 }
                            .buttonStyle(PillButtonStyle(color: .red))
                    }
                }

                Text("Plain text in a card")
                    .card(cornerRadius: 8)
            }
            .padding()
        }
        .background(Color(.systemGroupedBackground))
    }
}

#Preview {
    ComponentsGallery()
}
