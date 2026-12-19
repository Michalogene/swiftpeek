import SwiftUI

enum WorkoutPhase: CaseIterable {
    case warmUp
    case work
    case rest
    case cooldown

    var title: String {
        switch self {
        case .warmUp: "Warm up"
        case .work: "Work"
        case .rest: "Rest"
        case .cooldown: "Cool down"
        }
    }

    var seconds: Int {
        switch self {
        case .warmUp: 60
        case .work: 40
        case .rest: 20
        case .cooldown: 45
        }
    }

    var tint: Color {
        switch self {
        case .warmUp: .yellow
        case .work: .red
        case .rest: .mint
        case .cooldown: .blue
        }
    }
}

struct ProgressArc: Shape {
    var progress: Double

    var animatableData: Double {
        get { progress }
        set { progress = newValue }
    }

    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.addArc(
            center: CGPoint(x: rect.midX, y: rect.midY),
            radius: min(rect.width, rect.height) / 2 - 9,
            startAngle: .degrees(-90),
            endAngle: .degrees(-90 + 360 * min(max(progress, 0), 1)),
            clockwise: false
        )
        return path
    }
}

@Observable
@MainActor
final class IntervalTimer {
    private(set) var steps: [WorkoutPhase] = {
        var list: [WorkoutPhase] = [.warmUp]
        for _ in 0..<4 {
            list.append(.work)
            list.append(.rest)
        }
        list.append(.cooldown)
        return list
    }()
    private(set) var stepIndex = 0
    private(set) var remaining: Double = 60
    private(set) var isRunning = false
    private(set) var completedWork = 0
    private var task: Task<Void, Never>?

    var currentPhase: WorkoutPhase {
        steps[stepIndex]
    }

    var phaseDuration: Double {
        Double(currentPhase.seconds)
    }

    var progress: Double {
        1 - remaining / phaseDuration
    }

    var totalSeconds: Int {
        steps.reduce(0) { $0 + $1.seconds }
    }

    var isFinished: Bool {
        stepIndex == steps.count - 1 && remaining <= 0
    }

    func toggle() {
        if isRunning {
            stop()
        } else {
            start()
        }
    }

    func start() {
        guard !isFinished else { return }
        isRunning = true
        task?.cancel()
        task = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(100))
                guard let self, !Task.isCancelled else { return }
                self.tick(0.1)
            }
        }
    }

    func stop() {
        isRunning = false
        task?.cancel()
    }

    func reset() {
        stop()
        stepIndex = 0
        remaining = phaseDuration
        completedWork = 0
    }

    func skip() {
        advance()
    }

    private func tick(_ delta: Double) {
        guard isRunning else { return }
        remaining -= delta
        if remaining <= 0 {
            advance()
        }
    }

    private func advance() {
        if currentPhase == .work {
            completedWork += 1
        }
        if stepIndex + 1 < steps.count {
            stepIndex += 1
            remaining = phaseDuration
        } else {
            remaining = 0
            stop()
        }
    }
}

struct WorkoutTimer: View {
    @State private var timer = IntervalTimer()

    var body: some View {
        ZStack {
            timer.currentPhase.tint.opacity(0.12)
                .ignoresSafeArea()
                .animation(.easeInOut(duration: 0.8), value: timer.currentPhase)
            VStack(spacing: 32) {
                header
                clockFace
                roundDots
                controls
            }
            .padding(28)
        }
    }

    private var header: some View {
        VStack(spacing: 4) {
            Text(timer.currentPhase.title.uppercased())
                .font(.caption.weight(.heavy))
                .tracking(2)
                .foregroundStyle(timer.currentPhase.tint)
                .contentTransition(.opacity)
            Text("Interval Session")
                .font(.title2.bold())
            Text("\(timer.totalSeconds / 60) min total")
                .font(.footnote)
                .foregroundStyle(.secondary)
        }
    }

    private var clockFace: some View {
        ZStack {
            Circle()
                .stroke(Color.secondary.opacity(0.2), lineWidth: 18)
            ProgressArc(progress: timer.progress)
                .stroke(timer.currentPhase.tint.gradient, style: StrokeStyle(lineWidth: 18, lineCap: .round))
            ForEach(0..<60, id: \.self) { tick in
                Capsule()
                    .fill(Color.secondary.opacity(0.5))
                    .frame(width: 2, height: tick % 5 == 0 ? 14 : 7)
                    .offset(y: -128)
                    .rotationEffect(.degrees(Double(tick) * 6))
            }
            VStack(spacing: 8) {
                Image(systemName: timer.isRunning ? "figure.run" : "pause")
                    .font(.system(size: 44, weight: .semibold))
                    .foregroundStyle(timer.currentPhase.tint.gradient)
                    .symbolEffect(.bounce, value: timer.currentPhase)
                    .contentTransition(.symbolEffect(.replace))
                Text(timeString(timer.remaining))
                    .font(.system(size: 60, weight: .semibold, design: .rounded).monospacedDigit())
                    .contentTransition(.numericText(countsDown: true))
                    .animation(.snappy, value: timer.remaining.rounded(.up))
            }
        }
        .frame(width: 290, height: 290)
        .animation(.linear(duration: 0.1), value: timer.progress)
    }

    private var roundDots: some View {
        HStack(spacing: 8) {
            ForEach(0..<4, id: \.self) { index in
                Capsule()
                    .fill(index < timer.completedWork ? Color.red : Color.secondary.opacity(0.25))
                    .frame(width: 28, height: 8)
                    .animation(.spring, value: timer.completedWork)
            }
        }
    }

    private var controls: some View {
        HStack(spacing: 40) {
            Button {
                timer.reset()
            } label: {
                Image(systemName: "arrow.counterclockwise")
                    .font(.title2)
                    .frame(width: 56, height: 56)
                    .background(.thinMaterial, in: Circle())
            }
            Button {
                withAnimation(.bouncy) {
                    timer.toggle()
                }
            } label: {
                Image(systemName: timer.isRunning ? "pause.fill" : "play.fill")
                    .font(.largeTitle)
                    .foregroundStyle(.white)
                    .frame(width: 84, height: 84)
                    .background(timer.currentPhase.tint.gradient, in: Circle())
                    .contentTransition(.symbolEffect(.replace))
            }
            .disabled(timer.isFinished)
            Button {
                timer.skip()
            } label: {
                Image(systemName: "forward.end.fill")
                    .font(.title2)
                    .frame(width: 56, height: 56)
                    .background(.thinMaterial, in: Circle())
            }
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.impact(weight: .medium), trigger: timer.currentPhase)
    }

    private func timeString(_ seconds: Double) -> String {
        let total = max(0, Int(seconds.rounded(.up)))
        return String(format: "%02d:%02d", total / 60, total % 60)
    }
}

#Preview {
    WorkoutTimer()
}

#Preview("Dark") {
    WorkoutTimer()
        .preferredColorScheme(.dark)
}
