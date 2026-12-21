import SwiftUI

/// Stage 19a: `Canvas` — paths, gradients, transforms and opacity, text, images, symbols,
/// layers with filters.
struct CanvasView: View {
    var body: some View {
        VStack(spacing: 20) {
            Canvas { context, size in
                let r = CGRect(origin: .zero, size: size)
                context.fill(
                    Path(roundedRect: r, cornerRadius: 16),
                    with: .linearGradient(
                        Gradient(colors: [.blue, .purple]),
                        startPoint: .zero,
                        endPoint: CGPoint(x: size.width, y: size.height)
                    )
                )
                for i in 0..<6 {
                    var c = context
                    c.opacity = 1 - Double(i) * 0.15
                    c.translateBy(x: 30 + CGFloat(i) * 40, y: 40)
                    c.rotate(by: .degrees(Double(i) * 15))
                    c.fill(Path(CGRect(x: -12, y: -12, width: 24, height: 24)), with: .color(.white))
                }
                context.stroke(
                    Path { p in
                        p.move(to: CGPoint(x: 10, y: 80))
                        p.addLine(to: CGPoint(x: size.width - 10, y: 80))
                    },
                    with: .color(.orange),
                    style: StrokeStyle(lineWidth: 3, dash: [6, 4])
                )
                let text = context.resolve(Text("Canvas").font(.title).bold().foregroundColor(.white))
                let m = text.measure(in: size)
                context.draw(text, at: CGPoint(x: size.width - m.width / 2 - 12, y: size.height - m.height / 2 - 10))
                context.drawLayer { layer in
                    layer.addFilter(.alphaThreshold(min: 0.5, color: .green))
                    layer.addFilter(.blur(radius: 8))
                    layer.drawLayer { inner in
                        inner.fill(Path(ellipseIn: CGRect(x: 20, y: 95, width: 44, height: 44)), with: .color(.black))
                        inner.fill(Path(ellipseIn: CGRect(x: 56, y: 95, width: 44, height: 44)), with: .color(.black))
                    }
                }
                if let dot = context.resolveSymbol(id: 1) {
                    context.draw(dot, at: CGPoint(x: 150, y: 117))
                }
                context.draw(Image(systemName: "star.fill"), at: CGPoint(x: 190, y: 117))
            } symbols: {
                Circle().fill(.red).frame(width: 20, height: 20).tag(1)
            }
            .frame(width: 320, height: 160)
            .accessibilityIdentifier("canvas")
            Canvas { context, size in
                let center = CGPoint(x: size.width / 2, y: size.height / 2)
                for i in 0..<12 {
                    var spoke = Path()
                    spoke.move(to: center)
                    let a = Double(i) / 12 * 2 * .pi
                    spoke.addLine(to: CGPoint(x: center.x + cos(a) * 50, y: center.y + sin(a) * 50))
                    context.stroke(spoke, with: .color(Color(hue: Double(i) / 12, saturation: 0.8, brightness: 0.9)), lineWidth: 4)
                }
                context.fill(Path(ellipseIn: CGRect(x: center.x - 10, y: center.y - 10, width: 20, height: 20)), with: .color(.black))
            }
            .frame(width: 120, height: 120)
            .accessibilityIdentifier("spokes")
        }
    }
}

#Preview {
    CanvasView()
}
