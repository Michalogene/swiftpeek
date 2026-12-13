import SwiftUI

struct PaddingView: View {
    var body: some View {
        VStack(spacing: 12) {
            Text("Default padding")
                .padding()
                .background(Color.blue.opacity(0.2))
                .accessibilityIdentifier("default")
            Text("Horizontal 32")
                .padding(.horizontal, 32)
                .background(Color.green.opacity(0.2))
                .accessibilityIdentifier("horizontal")
            Text("Top 40, leading 8")
                .padding(.top, 40)
                .padding(.leading, 8)
                .background(Color.orange.opacity(0.2))
                .accessibilityIdentifier("top-leading")
            Text("Edge insets")
                .padding(EdgeInsets(top: 4, leading: 24, bottom: 16, trailing: 2))
                .background(Color.purple.opacity(0.2))
                .accessibilityIdentifier("edge-insets")
            Text("Nested")
                .padding(4)
                .background(Color.red.opacity(0.3))
                .padding(12)
                .background(Color.red.opacity(0.15))
                .accessibilityIdentifier("nested")
        }
    }
}

#Preview {
    PaddingView()
}
