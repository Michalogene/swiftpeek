import SwiftUI

struct BackgroundOverlayView: View {
    var body: some View {
        VStack(spacing: 32) {
            Text("Badge")
                .font(.title2)
                .padding(24)
                .background(Color.blue, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                .foregroundStyle(.white)
                .accessibilityIdentifier("badge")
                .overlay(alignment: .topTrailing) {
                    Circle()
                        .fill(Color.red)
                        .frame(width: 24, height: 24)
                        .offset(x: 8, y: -8)
                        .accessibilityIdentifier("badge-dot")
                }

            Text("Bordered")
                .padding(12)
                .border(Color.green, width: 3)
                .accessibilityIdentifier("bordered")

            Circle()
                .fill(Color.orange)
                .frame(width: 80, height: 80)
                .overlay {
                    Text("42").font(.title).bold().foregroundStyle(.white)
                }
                .background {
                    Rectangle().fill(Color.gray.opacity(0.3)).frame(width: 120, height: 40)
                }
                .accessibilityIdentifier("circle")
        }
    }
}

#Preview {
    BackgroundOverlayView()
}
