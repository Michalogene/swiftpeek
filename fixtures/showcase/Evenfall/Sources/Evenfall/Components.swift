import SwiftUI

extension Color {
    static let coral = Color(red: 1, green: 0.40, blue: 0.27)
    static let ember = Color(red: 0.90, green: 0.26, blue: 0.15)
    static let cream = Color(red: 1, green: 0.96, blue: 0.90)
}

/// The sky, the light the flower gives, and the scent that leaves it.
struct Atmosphere: View {
    let sky: NightSky
    let night: Night

    var body: some View {
        let base = sky.color(at: night.minute)
        let open = night.openness
        ZStack {
            base.color
            LinearGradient(
                stops: [
                    .init(color: .black.opacity(0.34), location: 0),
                    .init(color: .clear, location: 0.42),
                    .init(color: .clear, location: 0.60),
                    .init(color: .black.opacity(0.42), location: 1),
                ],
                startPoint: .top, endPoint: .bottom
            )
            RadialGradient(
                colors: [
                    base.mixed(with: RGB(0xFFF1DC), by: 0.20 + 0.34 * open).color,
                    base.color.opacity(0),
                ],
                center: UnitPoint(x: 0.5, y: 0.45), startRadius: 10, endRadius: 330
            )
            .opacity(0.9)
            Scent(night: night)
        }
        .ignoresSafeArea()
    }
}

/// Pollen that rises with the hours. It is a function of the time, so it follows the finger.
struct Scent: View {
    let night: Night

    var body: some View {
        Canvas { context, size in
            for i in 0..<34 {
                let seed = Double(i)
                let lane = (seed * 0.618).truncatingRemainder(dividingBy: 1)
                let rise = (seed * 0.377 + night.progress * (1.4 + lane)).truncatingRemainder(dividingBy: 1)
                let sway = sin(rise * 7 + seed) * 16
                let x = size.width * (0.04 + 0.92 * lane) + sway
                let y = size.height * (0.74 - 0.66 * rise)
                let r = 0.9 + 1.7 * (seed * 0.271).truncatingRemainder(dividingBy: 1)
                let glow = sin(rise * .pi) * night.openness * 0.85
                context.fill(
                    Path(ellipseIn: CGRect(x: x - r, y: y - r, width: r * 2, height: r * 2)),
                    with: .color(Color.cream.opacity(glow))
                )
            }
        }
    }
}

struct Flower: View {
    let night: Night

    var body: some View {
        let number = String(format: "%03d", night.frame)
        Image("bloom-\(number)", bundle: .module)
            .resizable()
            .mask { Image("shape-\(number)", bundle: .module).resizable() }
            .frame(width: 530, height: 530)
            .frame(width: 402)
            .accessibilityLabel("Queen of the Night, \(Int(night.openness * 100)) percent open")
    }
}

/// The hour, set as large as the screen allows. Every digit keeps its own column.
struct ClockFace: View {
    let time: String

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Array(time.enumerated()), id: \.offset) { _, digit in
                Text(String(digit))
                    .frame(width: digit == ":" ? 36 : 85.5)
            }
        }
        .font(.system(size: 140, weight: .semibold))
        .fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(time)
    }
}

struct Header: View {
    @Binding var showsNotes: Bool

    var body: some View {
        HStack {
            Text("Evenfall")
                .font(.system(size: 19, weight: .semibold))
                .tracking(-0.4)
            Spacer()
            Button {
                showsNotes.toggle()
            } label: {
                Image(systemName: showsNotes ? "xmark" : "leaf")
                    .font(.system(size: 17, weight: .medium))
                    .frame(width: 44, height: 44)
                    .background(.white.opacity(0.16), in: Circle())
            }
            .accessibilityLabel(showsNotes ? "Close the notes" : "Field notes")
        }
        .padding(.top, 2)
    }
}

struct Caption: View {
    let night: Night
    let showsNotes: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(showsNotes ? "Queen of the Night" : night.stage.title)
                .font(.system(size: 34, weight: .semibold))
                .tracking(-1.2)
            Text(showsNotes ? "A tree-dwelling cactus that flowers for moths." : night.stage.line)
                .font(.system(size: 16))
                .lineSpacing(2)
                .foregroundStyle(.white.opacity(0.9))
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// The night as a petal: each line is ten minutes, its height is how open the flower is.
struct BloomRuler: View {
    let night: Night

    var body: some View {
        VStack(spacing: 6) {
            Canvas { context, size in
                let middle = size.height / 2
                for i in 0...60 {
                    let minute = Double(i) * 10
                    let x = 1 + (size.width - 2) * minute / Night.length
                    let half = 2 + (middle - 5) * Night.openness(at: minute)
                    var line = Path()
                    line.move(to: CGPoint(x: x, y: middle - half))
                    line.addLine(to: CGPoint(x: x, y: middle + half))
                    let past = minute <= night.minute
                    context.stroke(
                        line,
                        with: .color(.white.opacity(past ? 0.95 : 0.34)),
                        style: StrokeStyle(lineWidth: 2, lineCap: .round)
                    )
                }
                let x = 1 + (size.width - 2) * night.progress
                let needle = CGRect(x: x - 4, y: 0, width: 8, height: size.height)
                context.fill(Path(roundedRect: needle, cornerRadius: 4), with: .color(.white))
                context.fill(Path(roundedRect: needle.insetBy(dx: 2, dy: 2), cornerRadius: 2), with: .color(.coral))
            }
            .frame(height: 46)

            HStack {
                Text("19:00")
                Spacer()
                Text("Midnight")
                Spacer()
                Text("05:00")
            }
            .font(.system(size: 12, weight: .medium))
            .monospacedDigit()
            .foregroundStyle(.white.opacity(0.82))
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Time of the night")
        .accessibilityValue(night.clock)
    }
}

struct WakeButton: View {
    let time: String
    @Binding var alarm: String?
    let ink: RGB

    var body: some View {
        let isSet = alarm == time
        Button {
            alarm = isSet ? nil : time
        } label: {
            HStack(spacing: 10) {
                Image(systemName: isSet ? "checkmark" : "bell.fill")
                    .font(.system(size: 16, weight: .semibold))
                Text(isSet ? "We will wake you at \(time)" : "Wake me at \(time)")
                    .font(.system(size: 17, weight: .semibold))
                    .monospacedDigit()
            }
            .frame(maxWidth: .infinity)
            .frame(height: 56)
            .foregroundStyle(isSet ? Color.white : ink.color)
            .background(isSet ? Color.ember : Color.cream, in: Capsule())
        }
        .buttonStyle(.plain)
    }
}

/// Hairlines from the flower to what it is made of.
struct FieldNotes: View {
    var body: some View {
        ZStack {
            Note(title: "13 rays", detail: "stigma", x: 78, y: 134, dx: 126, dy: 148)
            Note(title: "170 stamens", detail: "heavy with pollen", x: 318, y: 134, dx: -74, dy: 146)
            Note(title: "37 petals", detail: "in four rings", x: 74, y: 570, dx: 82, dy: -116)
            Note(title: "25 sepals", detail: "folded back", x: 330, y: 570, dx: -14, dy: -94)
        }
        .frame(width: 402, height: 874)
        .ignoresSafeArea()
    }
}

struct Note: View {
    let title: String
    let detail: String
    let x, y, dx, dy: Double

    var body: some View {
        let up = dy < 0
        ZStack {
            Path { path in
                path.move(to: CGPoint(x: x, y: y + (up ? -22 : 22)))
                path.addLine(to: CGPoint(x: x + dx, y: y + dy))
            }
            .stroke(.white, lineWidth: 1)
            Circle()
                .fill(Color.coral)
                .stroke(.white, lineWidth: 1.5)
                .frame(width: 9, height: 9)
                .position(x: x + dx, y: y + dy)
            VStack(spacing: 1) {
                Text(title).font(.system(size: 16, weight: .semibold))
                Text(detail).font(.system(size: 13)).foregroundStyle(.white.opacity(0.8))
            }
            .fixedSize()
            .position(x: x, y: y)
        }
    }
}
