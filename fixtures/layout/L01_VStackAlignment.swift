import SwiftUI

struct VStackAlignmentView: View {
    var body: some View {
        VStack(spacing: 24) {
            VStack(alignment: .leading, spacing: 8) {
                Text("Leading")
                Text("A longer line of text")
                Text("Short")
            }
            .background(Color.yellow.opacity(0.3))

            VStack(alignment: .trailing, spacing: 0) {
                Text("Trailing")
                Text("No spacing between lines")
            }
            .background(Color.green.opacity(0.3))

            VStack {
                Text("Centered")
                Text("Default spacing")
            }
            .background(Color.blue.opacity(0.3))
        }
    }
}

#Preview {
    VStackAlignmentView()
}
