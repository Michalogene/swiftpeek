import SwiftUI

/// Stage 19a: paths — a custom shape, stroke styles, trim, curves and arcs, rotation.
struct Wedge: Shape {
    func path(in rect: CGRect) -> Path {
        var p = Path()
        p.move(to: CGPoint(x: rect.midX, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
        p.addLine(to: CGPoint(x: rect.minX, y: rect.maxY))
        p.closeSubpath()
        return p
    }
}

struct PathsView: View {
    var body: some View {
        VStack(spacing: 20) {
            HStack(spacing: 20) {
                Wedge()
                    .fill(.red)
                    .frame(width: 80, height: 60)
                    .accessibilityIdentifier("wedge")
                Wedge()
                    .stroke(.blue, style: StrokeStyle(lineWidth: 4, lineCap: .round, lineJoin: .round, dash: [8, 6]))
                    .frame(width: 80, height: 60)
                    .accessibilityIdentifier("dashed")
                Circle()
                    .trim(from: 0, to: 0.75)
                    .stroke(.orange, style: StrokeStyle(lineWidth: 8, lineCap: .round))
                    .rotationEffect(.degrees(-90))
                    .frame(width: 60, height: 60)
                    .accessibilityIdentifier("ring")
            }
            Path { p in
                p.move(to: CGPoint(x: 0, y: 30))
                p.addCurve(
                    to: CGPoint(x: 240, y: 30),
                    control1: CGPoint(x: 80, y: -20),
                    control2: CGPoint(x: 160, y: 80)
                )
            }
            .stroke(.green, lineWidth: 3)
            .frame(width: 240, height: 60)
            .accessibilityIdentifier("curve")
            Path { p in
                p.move(to: CGPoint(x: 40, y: 40))
                p.addArc(
                    center: CGPoint(x: 40, y: 40), radius: 36,
                    startAngle: .degrees(0), endAngle: .degrees(270), clockwise: false
                )
                p.closeSubpath()
            }
            .fill(.purple)
            .frame(width: 80, height: 80)
            .accessibilityIdentifier("pie")
            HStack(spacing: 30) {
                Rectangle()
                    .fill(.teal)
                    .frame(width: 50, height: 50)
                    .rotationEffect(.degrees(45))
                    .accessibilityIdentifier("diamond")
                Text("Tilted")
                    .font(.title2)
                    .rotationEffect(.degrees(-12), anchor: .leading)
                    .accessibilityIdentifier("tilted")
                Image(systemName: "star.fill")
                    .font(.largeTitle)
                    .foregroundStyle(.yellow)
                    .rotationEffect(.degrees(20))
            }
            RoundedRectangle(cornerRadius: 12)
                .strokeBorder(.indigo, lineWidth: 6)
                .frame(width: 200, height: 50)
                .accessibilityIdentifier("border")
        }
    }
}

#Preview {
    PathsView()
}
