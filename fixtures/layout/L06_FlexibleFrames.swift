import SwiftUI

struct FlexibleFramesView: View {
    var body: some View {
        VStack(spacing: 12) {
            Text("Full width, leading")
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.cyan.opacity(0.3))
                .accessibilityIdentifier("leading")
            Text("Full width, trailing")
                .frame(maxWidth: .infinity, alignment: .trailing)
                .background(Color.cyan.opacity(0.3))
                .accessibilityIdentifier("trailing")
            Text("Min height 80")
                .frame(minHeight: 80)
                .background(Color.orange.opacity(0.3))
                .accessibilityIdentifier("min-height")
            Text("Between 100 and 150 wide")
                .frame(minWidth: 100, maxWidth: 150)
                .background(Color.green.opacity(0.3))
                .accessibilityIdentifier("min-max-width")
            Color.indigo
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityIdentifier("fill")
        }
        .padding()
    }
}

#Preview {
    FlexibleFramesView()
}
