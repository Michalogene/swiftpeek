import SwiftUI

struct PlayerView: View {
    @State private var isPlaying = false
    @State private var progress = 0.35
    @State private var volume = 0.6
    @State private var isLiked = false

    let title = "Northern Lights"
    let artist = "The Quiet Hours"
    let duration = 214.0

    var body: some View {
        ZStack {
            LinearGradient(colors: [.indigo, .black], startPoint: .top, endPoint: .bottom)
                .ignoresSafeArea()

            VStack(spacing: 28) {
                Capsule()
                    .fill(.white.opacity(0.4))
                    .frame(width: 40, height: 5)

                RoundedRectangle(cornerRadius: 12)
                    .fill(
                        AngularGradient(colors: [.purple, .blue, .teal, .purple], center: .center)
                    )
                    .aspectRatio(1, contentMode: .fit)
                    .overlay {
                        Image(systemName: "music.note")
                            .font(.system(size: 90, weight: .light))
                            .foregroundStyle(.white.opacity(0.8))
                    }
                    .shadow(color: .black.opacity(0.4), radius: 20, y: 10)
                    .scaleEffect(isPlaying ? 1 : 0.85)

                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(title)
                            .font(.title2.bold())
                        Text(artist)
                            .font(.title3)
                            .opacity(0.7)
                    }
                    Spacer()
                    Button {
                        isLiked.toggle()
                    } label: {
                        Image(systemName: isLiked ? "heart.fill" : "heart")
                            .font(.title2)
                    }
                }

                VStack(spacing: 6) {
                    Slider(value: $progress)
                        .tint(.white)
                    HStack {
                        Text(timeString(progress * duration))
                        Spacer()
                        Text("-" + timeString((1 - progress) * duration))
                    }
                    .font(.caption.monospacedDigit())
                    .opacity(0.7)
                }

                HStack(spacing: 48) {
                    Button {} label: { Image(systemName: "backward.fill") }
                    Button {
                        withAnimation(.spring(duration: 0.4)) {
                            isPlaying.toggle()
                        }
                    } label: {
                        Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                            .font(.system(size: 44))
                            .contentTransition(.symbolEffect(.replace))
  .padding()            }
                    Button {} label: { Image(systemName: "forward.fill") }
                }
                .font(.title)

                HStack(spacing: 12) {
                    Image(systemName: "speaker.fill")
                    Slider(value: $volume)
                    Image(systemName: "speaker.wave.3.fill")
                }
                .font(.caption)
                .opacity(0.8)
            }
            .padding(.horizontal, 28)
            .foregroundStyle(.white)
            .tint(.white)
        }
    }

    private func timeString(_ seconds: Double) -> String {
        let total = Int(seconds.rounded())
        return String(format: "%d:%02d", total / 60, total % 60)
    }
}

#Preview {
    PlayerView()
        .preferredColorScheme(.dark)
}
