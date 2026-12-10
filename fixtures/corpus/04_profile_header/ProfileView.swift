import SwiftUI

struct Stat: Identifiable {
    let id = UUID()
    let value: String
    let label: String
}

struct ProfileView: View {
    @State private var isFollowing = false

    private let stats = [
        Stat(value: "248", label: "Posts"),
        Stat(value: "12.5K", label: "Followers"),
        Stat(value: "389", label: "Following"),
    ]

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                ZStack(alignment: .bottomTrailing) {
                    Circle()
                        .fill(
                            LinearGradient(
                                colors: [.orange, .pink],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                        .frame(width: 112, height: 112)
                        .overlay {
                            Text("JA")
                                .font(.system(size: 40, weight: .semibold))
                                .foregroundStyle(.white)
                        }

                    Image(systemName: "checkmark.seal.fill")
                        .font(.title2)
                        .foregroundStyle(.white, .blue)
                        .background(Circle().fill(.background))
                }

                VStack(spacing: 4) {
                    Text("Jordan Avery")
                        .font(.title2.bold())
                    Text("@javery · Product designer")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }

                HStack {
                    ForEach(stats) { stat in
                        VStack(spacing: 2) {
                            Text(stat.value)
                                .font(.headline)
                            Text(stat.label)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        .frame(maxWidth: .infinity)
                    }
                }
                .padding(.vertical, 12)
                .background(.fill.tertiary, in: RoundedRectangle(cornerRadius: 14, style: .continuous))

                HStack(spacing: 12) {
                    Button {
                        isFollowing.toggle()
                    } label: {
                        Text(isFollowing ? "Following" : "Follow")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(isFollowing ? .gray : .accentColor)

                    Button {
                    } label: {
                        Image(systemName: "envelope")
                    }
                    .buttonStyle(.bordered)
                }
                .controlSize(.large)

                Text("Designing calm interfaces. Coffee, film cameras and long walks.")
                    .multilineTextAlignment(.center)
                    .foregroundStyle(.secondary)
                    .padding(.horizontal)
            }
            .padding()
        }
    }
}

#Preview {
    ProfileView()
}
