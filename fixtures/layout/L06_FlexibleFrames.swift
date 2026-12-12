import SwiftUI

struct FlexibleFramesView: View {
    var body: some View {
        VStack(spacing: 12) {
            Text("Full width, leading")
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.cyan.opacity(0.3))
            Text("Full width, trailing")
                .frame(maxWidth: .infinity, alignment: .trailing)
                .background(Color.cyan.opacity(0.3))
            Text("Min height 80")
                .frame(minHeight: 80)
                .background(Color.orange.opacity(0.3))
            Text("Between 100 and 150 wide")
                .frame(minWidth: 100, maxWidth: 150)
                .background(Color.green.opacity(0.3))
            Color.indigo
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding()
    }
}

#Preview {
    FlexibleFramesView()
}
