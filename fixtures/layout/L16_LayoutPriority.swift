import SwiftUI

struct LayoutPriorityView: View {
    var body: some View {
        VStack(spacing: 20) {
            HStack {
                Text("The first label is quite long and wraps")
                    .background(Color.yellow.opacity(0.3))
                Text("The second label is long too")
                    .background(Color.green.opacity(0.3))
            }
            HStack {
                Text("The first label is quite long and wraps")
                    .background(Color.yellow.opacity(0.3))
                Text("The second label has priority")
                    .layoutPriority(1)
                    .background(Color.green.opacity(0.3))
            }
            HStack {
                Text("Truncated with a line limit of one")
                    .lineLimit(1)
                Text("Kept")
                    .layoutPriority(1)
            }
            .background(Color.blue.opacity(0.2))
        }
        .padding()
    }
}

#Preview {
    LayoutPriorityView()
}
