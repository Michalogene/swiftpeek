import SwiftUI

struct DividersView: View {
    var body: some View {
        VStack(spacing: 12) {
            Text("Above").accessibilityIdentifier("above")
            Divider()
            Text("Below").accessibilityIdentifier("below")
            HStack(spacing: 12) {
                Text("Left").accessibilityIdentifier("left")
                Divider()
                Text("Right").accessibilityIdentifier("right")
            }
            .frame(height: 40)
            .accessibilityIdentifier("hstack")
            Divider().padding(.horizontal, 40).accessibilityIdentifier("padded-divider")
        }
        .padding()
    }
}

#Preview {
    DividersView()
}
