import SwiftUI

struct EffectsView: View {
    var body: some View {
        VStack(spacing: 28) {
            HStack(spacing: 16) {
                Color.red.frame(width: 60, height: 60).opacity(1)
                Color.red.frame(width: 60, height: 60).opacity(0.6).accessibilityIdentifier("red-60")
                Color.red.frame(width: 60, height: 60).opacity(0.25)
            }
            Color.blue
                .frame(width: 120, height: 120)
                .clipShape(Circle())
                .accessibilityIdentifier("blue-circle")
            Color.green
                .frame(width: 160, height: 80)
                .cornerRadius(20)
                .accessibilityIdentifier("green-corner")
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(Color.white)
                .frame(width: 200, height: 80)
                .shadow(color: .black.opacity(0.25), radius: 10, x: 0, y: 6)
                .accessibilityIdentifier("shadowed")
            Text("Hidden").hidden().accessibilityIdentifier("hidden")
            Text("Offset").offset(x: 40, y: -10).accessibilityIdentifier("offset")
        }
    }
}

#Preview {
    EffectsView()
}
