import SwiftUI

/// Some flowers open once, at night. Drag the hours to see when.
struct BloomView: View {
    let sky = NightSky.cobalt

    @State var night = Night(minute: 280)
    @State private var dragStart: Double?
    @State private var alarm: String?
    @State private var showsNotes = false

    var body: some View {
        ZStack {
            Atmosphere(sky: sky, night: night)

            ClockFace(time: night.clock)
                .opacity(showsNotes ? 0 : 1)
                .offset(y: -258)

            Flower(night: night)
                .scaleEffect(showsNotes ? 0.9 : 1)
                .offset(y: showsNotes ? -70 : -52)

            if showsNotes {
                FieldNotes()
            }

            VStack(alignment: .leading, spacing: 0) {
                Header(showsNotes: $showsNotes)
                Spacer()
                Caption(night: night, showsNotes: showsNotes)
                BloomRuler(night: night)
                    .padding(.top, 20)
                WakeButton(time: night.clock, alarm: $alarm, ink: sky.ink(at: night.minute))
                    .padding(.top, 18)
            }
            .padding(.horizontal, 24)
        }
        .foregroundStyle(.white)
        .contentShape(Rectangle())
        .gesture(scrub)
        .preferredColorScheme(.dark)
    }

    /// The whole screen is the control: 34 points of finger are one hour of night.
    private var scrub: some Gesture {
        DragGesture(minimumDistance: 2)
            .onChanged { drag in
                let start = dragStart ?? night.minute
                dragStart = start
                night.minute = start + drag.translation.width * 60 / 34
            }
            .onEnded { _ in dragStart = nil }
    }

    init(night: Night = Night(minute: 280)) {
        _night = State(initialValue: night)
    }
}

#Preview("Midnight") {
    BloomView()
}

#Preview("Dusk") {
    BloomView(night: Night(minute: 40))
}

#Preview("Opening") {
    BloomView(night: Night(minute: 160))
}

#Preview("Before dawn") {
    BloomView(night: Night(minute: 550))
}
