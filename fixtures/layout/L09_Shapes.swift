import SwiftUI

struct ShapesView: View {
    var body: some View {
        VStack(spacing: 20) {
            HStack(spacing: 12) {
                Rectangle().fill(Color.red)
                RoundedRectangle(cornerRadius: 16).fill(Color.orange)
                RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.yellow)
            }
            .frame(height: 80)
            HStack(spacing: 12) {
                Circle().fill(Color.green)
                Ellipse().fill(Color.teal)
                Capsule().fill(Color.blue)
            }
            .frame(height: 80)
            HStack(spacing: 12) {
                Circle().stroke(Color.purple, lineWidth: 4)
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
