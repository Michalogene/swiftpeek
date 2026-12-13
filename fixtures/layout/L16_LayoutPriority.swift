import SwiftUI

struct LayoutPriorityView: View {
    var body: some View {
        VStack(spacing: 20) {
            HStack {
                Text("The first label is quite long and wraps")
                    .background(Color.yellow.opacity(0.3))
                Text("The second label is long too")
                    .background(Color.green.opacity(0.3))
                    .accessibilityIdentifier("second-equal")
            }
            HStack {
                Text("The first label is quite long and wraps")
                    .background(Color.yellow.opacity(0.3))
                Text("The second label has priority")
                    .layoutPriority(1)
                    .background(Color.green.opacity(0.3))
                    .accessibilityIdentifier("second-priority")
            }
            HStack {
                Text("Truncated with a line limit of one")
                    .lineLimit(1)
                Text("Kept")
                    .layoutPriority(1)
                    .accessibilityIdentifier("kept")
            }
            .background(Color.blue.opacity(0.2))
            .accessibilityIdentifier("truncated-row")
        }
        .padding()
    }
}

#Preview {
    LayoutPriorityView()
}
