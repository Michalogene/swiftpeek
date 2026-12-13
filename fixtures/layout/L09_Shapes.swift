import SwiftUI

struct ShapesView: View {
    var body: some View {
        VStack(spacing: 20) {
            HStack(spacing: 12) {
                Rectangle().fill(Color.red).accessibilityIdentifier("rectangle")
                RoundedRectangle(cornerRadius: 16).fill(Color.orange).accessibilityIdentifier("rounded")
                RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.yellow)
            }
            .frame(height: 80)
            HStack(spacing: 12) {
                Circle().fill(Color.green).accessibilityIdentifier("circle")
                Ellipse().fill(Color.teal)
                Capsule().fill(Color.blue).accessibilityIdentifier("capsule")
            }
            .frame(height: 80)
            HStack(spacing: 12) {
                Circle().stroke(Color.purple, lineWidth: 4).accessibilityIdentifier("stroked-circle")
                RoundedRectangle(cornerRadius: 12).strokeBorder(Color.pink, lineWidth: 6)
                Capsule().stroke(lineWidth: 2)
            }
            .frame(height: 80)
        }
        .padding()
    }
}

#Preview {
    ShapesView()
}
