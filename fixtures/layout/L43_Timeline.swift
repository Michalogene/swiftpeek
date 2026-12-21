import SwiftUI

/// Stage 19a: `TimelineView` and the phase and keyframe animators, laid out on SwiftPeek's
/// virtual clock (ADR-0010).
struct TimelineFixtureView: View {
    var body: some View {
        VStack(spacing: 20) {
            TimelineView(.periodic(from: .now, by: 1)) { context in
                Circle().fill(.blue).frame(width: 40, height: 40)
            }
            .accessibilityIdentifier("periodic")
            TimelineView(.animation) { context in
                Canvas { gc, size in
                    gc.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.orange))
                }
                .frame(width: 120, height: 30)
            }
            .accessibilityIdentifier("animated")
            TimelineView(.everyMinute) { context in
                Text("Every minute")
            }
            .accessibilityIdentifier("minute")
            PhaseAnimator([0.5, 1.0]) { phase in
                RoundedRectangle(cornerRadius: 8)
                    .fill(.green)
                    .frame(width: 80, height: 40)
                    .opacity(phase)
            }
            .accessibilityIdentifier("phases")
            KeyframeAnimator(initialValue: 1.0) { scale in
                Capsule()
                    .fill(.purple)
                    .frame(width: 100, height: 30)
                    .scaleEffect(scale)
            } keyframes: { _ in
                LinearKeyframe(1.2, duration: 0.5)
            }
            .accessibilityIdentifier("keyframes")
            TimelineView(.periodic(from: .now, by: 1)) { context in
                Text(context.date, style: .time)
                    .font(.title.monospacedDigit())
            }
        }
    }
}

#Preview {
    TimelineFixtureView()
}
