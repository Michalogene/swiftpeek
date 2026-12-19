import SwiftUI

struct Track: Identifiable, Hashable {
    let id = UUID()
    let title: String
    let artist: String
    let album: String
    let durationSeconds: Int
    let colors: [Color]

    static let queue: [Track] = [
        Track(title: "Midnight Harbor", artist: "Lena Vos", album: "Tidal Lines", durationSeconds: 214, colors: [.teal, .indigo]),
        Track(title: "Paper Lanterns", artist: "Osei & the Rivers", album: "Small Hours", durationSeconds: 187, colors: [.orange, .pink]),
        Track(title: "Glass Orchard", artist: "Marta Kovač", album: "Glass Orchard", durationSeconds: 252, colors: [.green, .mint]),
        Track(title: "Night Bus to Kraków", artist: "Jonas Reyes", album: "City Static", durationSeconds: 199, colors: [.purple, .blue]),
        Track(title: "Slow Thunder", artist: "The Lowlights", album: "Weather Report", durationSeconds: 231, colors: [.gray, .indigo])
    ]
}

@Observable
@MainActor
final class PlayerModel {
    enum RepeatMode: CaseIterable {
        case off
        case all
        case one
    }

    private(set) var queue: [Track] = Track.queue
    private(set) var currentIndex = 0
    private(set) var isPlaying = false
    private(set) var elapsed: Double = 42
    var isShuffling = false
    var repeatMode: RepeatMode = .off
    private var ticker: Task<Void, Never>?

    var current: Track {
        queue[currentIndex]
    }

    var progress: Double {
        elapsed / Double(current.durationSeconds)
    }

    func togglePlayback() {
        if isPlaying {
            pause()
        } else {
            play()
        }
    }

    func play() {
        isPlaying = true
        ticker?.cancel()
        ticker = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(1))
                guard let self, !Task.isCancelled else { return }
                self.tick()
            }
        }
    }

    func pause() {
        isPlaying = false
        ticker?.cancel()
    }

    func next() {
        advance(by: 1)
    }

    func previous() {
        if elapsed > 3 {
            elapsed = 0
        } else {
            advance(by: -1)
        }
    }

    func select(_ index: Int) {
        currentIndex = index
        elapsed = 0
        play()
    }

    func seek(to fraction: Double) {
        elapsed = fraction * Double(current.durationSeconds)
    }

    func cycleRepeat() {
        let modes = RepeatMode.allCases
        let index = modes.firstIndex(of: repeatMode) ?? 0
        repeatMode = modes[(index + 1) % modes.count]
    }

    private func advance(by step: Int) {
        let count = queue.count
        if isShuffling && step > 0 {
            currentIndex = Int.random(in: 0..<count)
        } else {
            currentIndex = (currentIndex + step + count) % count
        }
        elapsed = 0
    }

    private func tick() {
        elapsed += 1
        guard elapsed >= Double(current.durationSeconds) else { return }
        switch repeatMode {
        case .one:
            elapsed = 0
        case .all:
            next()
        case .off:
            if currentIndex == queue.count - 1 {
                pause()
            } else {
                next()
            }
        }
    }
}

struct MusicPlayer: View {
    @State private var model = PlayerModel()
    @State private var showingQueue = false

    var body: some View {
        ZStack {
            LinearGradient(
                colors: model.current.colors + [Color.black.opacity(0.6)],
                startPoint: .top,
                endPoint: .bottom
            )
            .ignoresSafeArea()
            .animation(.easeInOut(duration: 0.8), value: model.current)
            VStack(spacing: 28) {
                grabber
                artwork
                trackInfo
                scrubber
                transportControls
                secondaryControls
            }
            .padding(24)
            .foregroundStyle(.white)
        }
        .sheet(isPresented: $showingQueue) {
            queueSheet
                .presentationDetents([.medium, .large])
        }
    }

    private var grabber: some View {
        Capsule()
            .fill(Color.white.opacity(0.4))
            .frame(width: 40, height: 5)
    }

    private var artwork: some View {
        RoundedRectangle(cornerRadius: 32, style: .continuous)
            .fill(
                LinearGradient(colors: model.current.colors, startPoint: .topLeading, endPoint: .bottomTrailing)
            )
            .overlay {
                Image(systemName: "waveform")
                    .font(.system(size: 96, weight: .light))
                    .symbolEffect(.variableColor.iterative, isActive: model.isPlaying)
                    .foregroundStyle(.white.opacity(0.9))
            }
            .aspectRatio(1, contentMode: .fit)
            .scaleEffect(model.isPlaying ? 1 : 0.86)
            .shadow(color: .black.opacity(0.35), radius: 30, y: 16)
            .animation(.spring(duration: 0.6, bounce: 0.3), value: model.isPlaying)
            .id(model.current.id)
            .transition(.opacity.combined(with: .scale(scale: 0.9)))
    }

    private var trackInfo: some View {
        VStack(spacing: 6) {
            Text(model.current.title)
                .font(.title2.bold())
                .contentTransition(.opacity)
            Text("\(model.current.artist) · \(model.current.album)")
                .font(.body)
                .opacity(0.75)
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity)
        .animation(.smooth, value: model.current)
    }

    private var scrubber: some View {
        VStack(spacing: 6) {
            Slider(value: Binding(get: { model.progress }, set: { model.seek(to: $0) }))
                .tint(.white)
            HStack {
                Text(timeString(model.elapsed))
                Spacer()
                Text("-" + timeString(Double(model.current.durationSeconds) - model.elapsed))
            }
            .font(.caption.monospacedDigit())
            .opacity(0.8)
        }
    }

    private var transportControls: some View {
        HStack(spacing: 44) {
            Button {
                model.previous()
            } label: {
                Image(systemName: "backward.fill")
                    .font(.title)
            }
            Button {
                withAnimation(.snappy) {
                    model.togglePlayback()
                }
            } label: {
                Image(systemName: model.isPlaying ? "pause.circle.fill" : "play.circle.fill")
                    .font(.system(size: 76))
                    .contentTransition(.symbolEffect(.replace.downUp))
            }
            Button {
                model.next()
            } label: {
                Image(systemName: "forward.fill")
                    .font(.title)
            }
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.impact(flexibility: .soft), trigger: model.isPlaying)
    }

    private var secondaryControls: some View {
        HStack {
            Button {
                model.isShuffling.toggle()
            } label: {
                Image(systemName: "shuffle")
                    .foregroundStyle(model.isShuffling ? Color.green : Color.white.opacity(0.6))
            }
            Spacer()
            Button {
                showingQueue = true
            } label: {
                Image(systemName: "list.bullet")
            }
            Spacer()
            Button {
                model.cycleRepeat()
            } label: {
                Image(systemName: repeatSymbol)
                    .foregroundStyle(model.repeatMode == .off ? Color.white.opacity(0.6) : Color.white)
                    .contentTransition(.symbolEffect(.replace))
            }
        }
        .font(.title3)
        .buttonStyle(.plain)
        .padding(.horizontal, 20)
    }

    private var repeatSymbol: String {
        model.repeatMode == .one ? "repeat.1" : "repeat"
    }

    private var queueSheet: some View {
        NavigationStack {
            List {
                ForEach(Array(model.queue.enumerated()), id: \.element.id) { index, track in
                    Button {
                        model.select(index)
                    } label: {
                        HStack(spacing: 12) {
                            RoundedRectangle(cornerRadius: 8)
                                .fill(LinearGradient(colors: track.colors, startPoint: .top, endPoint: .bottom))
                                .frame(width: 44, height: 44)
                            VStack(alignment: .leading) {
                                Text(track.title)
                                    .font(.body.weight(.medium))
                                Text(track.artist)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            if index == model.currentIndex {
                                Image(systemName: "waveform")
                                    .foregroundStyle(.tint)
                                    .symbolEffect(.variableColor.iterative, isActive: model.isPlaying)
                            }
                        }
                    }
                    .buttonStyle(.plain)
                }
            }
            .navigationTitle("Up Next")
            .navigationBarTitleDisplayMode(.inline)
        }
    }

    private func timeString(_ seconds: Double) -> String {
        let total = max(0, Int(seconds.rounded(.up)))
        return String(format: "%d:%02d", total / 60, total % 60)
    }
}

#Preview {
    MusicPlayer()
}

#Preview("Queue") {
    MusicPlayer()
        .preferredColorScheme(.dark)
}
