import SwiftUI

struct HStackSpacerView: View {
    var body: some View {
        VStack(spacing: 16) {
            HStack {
                Text("Left").accessibilityIdentifier("left")
                Spacer()
                Text("Right").accessibilityIdentifier("right")
            }
            .background(Color.orange.opacity(0.3))
            .accessibilityIdentifier("left-right")

            HStack {
                Spacer()
                Text("Centered by two spacers").accessibilityIdentifier("centered")
                Spacer()
            }
            .background(Color.mint.opacity(0.3))

            HStack(spacing: 0) {
                Color.red.frame(width: 40, height: 40).accessibilityIdentifier("red")
                Spacer(minLength: 100)
                Color.blue.frame(width: 40, height: 40).accessibilityIdentifier("blue")
            }
            .frame(width: 200)
            .background(Color.gray.opacity(0.2))
            .accessibilityIdentifier("fixed-row")

            Spacer()
            Text("Pushed to the bottom").accessibilityIdentifier("bottom")
        }
        .padding()
        .accessibilityIdentifier("root")
    }
}

#Preview {
    HStackSpacerView()
}
