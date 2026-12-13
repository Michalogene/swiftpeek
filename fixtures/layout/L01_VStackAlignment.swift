import SwiftUI

struct VStackAlignmentView: View {
    var body: some View {
        VStack(spacing: 24) {
            VStack(alignment: .leading, spacing: 8) {
                Text("Leading").accessibilityIdentifier("leading-1")
                Text("A longer line of text").accessibilityIdentifier("leading-2")
                Text("Short").accessibilityIdentifier("leading-3")
            }
            .background(Color.yellow.opacity(0.3))
            .accessibilityIdentifier("leading-stack")

            VStack(alignment: .trailing, spacing: 0) {
                Text("Trailing").accessibilityIdentifier("trailing-1")
                Text("No spacing between lines").accessibilityIdentifier("trailing-2")
            }
            .background(Color.green.opacity(0.3))
            .accessibilityIdentifier("trailing-stack")

            VStack {
                Text("Centered").accessibilityIdentifier("center-1")
                Text("Default spacing").accessibilityIdentifier("center-2")
            }
            .background(Color.blue.opacity(0.3))
            .accessibilityIdentifier("center-stack")
        }
    }
}

#Preview {
    VStackAlignmentView()
}
