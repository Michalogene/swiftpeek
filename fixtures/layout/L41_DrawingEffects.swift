import SwiftUI

/// Stage 19a: drawing effects — mask, blur, blend modes, color filters, angular gradient.
struct DrawingEffectsView: View {
    var body: some View {
        VStack(spacing: 20) {
            LinearGradient(colors: [.pink, .blue], startPoint: .leading, endPoint: .trailing)
                .frame(width: 260, height: 50)
                .mask {
                    Text("Masked").font(.largeTitle.bold())
                }
                .accessibilityIdentifier("masked")
            Text("Blurred")
                .font(.title)
                .blur(radius: 3)
                .accessibilityIdentifier("blurred")
            ZStack {
                Color.yellow
                Circle().fill(.blue).padding(8).blendMode(.multiply)
            }
            .frame(width: 120, height: 60)
            .compositingGroup()
            .accessibilityIdentifier("blend")
            HStack(spacing: 12) {
                Color.red.frame(width: 50, height: 50).colorMultiply(.yellow)
                Color.red.frame(width: 50, height: 50).saturation(0.2)
                Color.green.frame(width: 50, height: 50).grayscale(1)
                Color.blue.frame(width: 50, height: 50).hueRotation(.degrees(90))
                Color.orange.frame(width: 50, height: 50).brightness(0.2).contrast(0.8)
            }
            .accessibilityIdentifier("filters")
            AngularGradient(colors: [.red, .yellow, .green, .blue, .red], center: .center)
                .frame(width: 80, height: 80)
                .clipShape(Circle())
                .accessibilityIdentifier("wheel")
            Circle()
                .fill(.mint)
                .frame(width: 60, height: 60)
                .mask(alignment: .leading) {
                    Rectangle().frame(width: 30)
                }
                .accessibilityIdentifier("half")
        }
    }
}

#Preview {
    DrawingEffectsView()
}
