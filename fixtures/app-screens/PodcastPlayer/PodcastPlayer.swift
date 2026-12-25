import SwiftUI

struct Chapter: Identifiable {
    let id = UUID()
    let title: String
    let start: TimeInterval
}

@Observable
final class PlayerModel {
    var isPlaying = true
    var position: TimeInterval = 754
    let duration: TimeInterval = 2_880
    var speed: Double = 1.25
    var sleepTimer: Int?
    let chapters = [
        Chapter(title: "Cold open", start: 0),
        Chapter(title: "Why maps lie", start: 312),
        Chapter(title: "The island that wasn't there", start: 698),
        Chapter(title: "Listener mail", start: 2_140),
    ]

    var currentChapter: Chapter? { chapters.last { $0.start <= position } }

    func timeString(_ interval: TimeInterval) -> String {
        Duration.seconds(interval).formatted(.time(pattern: .minuteSecond(padMinuteToLength: 2)))
    }
}

struct PodcastPlayerView: View {
    @State private var player = PlayerModel()
    @State private var showChapters = true

    var body: some View {
        VStack(spacing: 28) {
            Capsule()
                .fill(.tertiary)
                .frame(width: 40, height: 5)
                .padding(.top, 8)

            artwork

            VStack(spacing: 6) {
                Text(player.currentChapter?.title ?? "—")
                    .font(.title2.bold())
                    .multilineTextAlignment(.center)
                    .contentTransition(.opacity)
                Text("Episode 118 · Phantom Islands")
                    .foregroundStyle(.secondary)
            }

            Waveform(progress: player.position / player.duration)
                .frame(height: 54)

            VStack(spacing: 4) {
                Slider(value: Bindable(player).position, in: 0...player.duration)
                    .tint(.white)
                HStack {
                    Text(player.timeString(player.position))
                    Spacer()
                    Text("-" + player.timeString(player.duration - player.position))
                }
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
            }

            controls
            footer
        }
        .padding(.horizontal, 28)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background {
            Rectangle()
                .fill(Color(hex: 0x1D3557).gradient)
                .overlay(.black.opacity(0.25))
                .ignoresSafeArea()
        }
        .environment(\.colorScheme, .dark)
    }

    private var artwork: some View {
        RoundedRectangle(cornerRadius: 24, style: .continuous)
            .fill(
                RadialGradient(colors: [Color(hex: 0xA8DADC), Color(hex: 0x457B9D)], center: .topLeading, startRadius: 10, endRadius: 380)
            )
            .aspectRatio(1, contentMode: .fit)
            .overlay {
                Canvas { context, size in
                    for index in 0..<7 {
                        let inset = CGFloat(index) * 18 + 30
                        let rect = CGRect(origin: .zero, size: size).insetBy(dx: inset, dy: inset * 1.2)
                        context.stroke(
                            Path(ellipseIn: rect),
                            with: .color(.white.opacity(0.15 + Double(index) * 0.1)),
                            style: StrokeStyle(lineWidth: 2, dash: [CGFloat(6 + index), 5])
                        )
                    }
                }
            }
            .overlay(alignment: .bottomLeading) {
                Text("ATLAS\nOF NOTHING")
                    .font(.system(size: 30, weight: .black, design: .serif))
                    .foregroundStyle(Color(hex: 0x1D3557))
                    .padding(20)
            }
            .shadow(color: .black.opacity(0.4), radius: 24, x: 0, y: 14)
            .padding(.horizontal, 12)
            .scaleEffect(player.isPlaying ? 1 : 0.85)
            .animation(.spring(response: 0.4, dampingFraction: 0.6), value: player.isPlaying)
    }

    private var controls: some View {
        HStack(spacing: 40) {
            Button { player.position -= 15 } label: { Image(systemName: "gobackward.15") }
                .font(.title)
            Button {
                player.isPlaying.toggle()
            } label: {
                Image(systemName: player.isPlaying ? "pause.circle.fill" : "play.circle.fill")
                    .font(.system(size: 72))
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(Color(hex: 0x1D3557), .white)
            }
            Button { player.position += 30 } label: { Image(systemName: "goforward.30") }
                .font(.title)
        }
        .buttonStyle(.plain)
    }

    private var footer: some View {
        HStack {
            Menu("\(player.speed.formatted())×") {
                ForEach([1, 1.25, 1.5, 2], id: \.self) { speed in
                    Button("\(speed, format: .number)×") { player.speed = speed }
                }
            }
            .font(.headline)
            Spacer()
            Button("Sleep", systemImage: "moon.zzz") { player.sleepTimer = 15 }
            Spacer()
            Button("Share", systemImage: "square.and.arrow.up") {}
            Spacer()
            Button("Chapters", systemImage: "list.bullet") { showChapters.toggle() }
        }
        .labelStyle(.iconOnly)
        .imageScale(.large)
        .foregroundStyle(.white.opacity(0.8))
    }
}

struct Waveform: View {
    let progress: Double
    private let bars = 48

    var body: some View {
        GeometryReader { proxy in
            HStack(alignment: .center, spacing: 3) {
                ForEach(0..<bars, id: \.self) { index in
                    let height = 0.25 + 0.75 * abs(sin(Double(index) * 0.7) * cos(Double(index) * 0.23))
                    Capsule()
                        .fill(Double(index) / Double(bars) < progress ? AnyShapeStyle(.white) : AnyShapeStyle(.white.opacity(0.25)))
                        .frame(height: proxy.size.height * height)
                }
            }
            .frame(maxHeight: .infinity)
        }
    }
}

extension Color {
    init(hex: UInt32, opacity: Double = 1) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255,
            opacity: opacity
        )
    }
}

#Preview {
    PodcastPlayerView()
}
