import SwiftUI

struct FixedFramesView: View {
    var body: some View {
        VStack(spacing: 12) {
            Text("Top leading")
                .frame(width: 240, height: 60, alignment: .topLeading)
                .background(Color.yellow.opacity(0.4))
            Text("Center")
                .frame(width: 240, height: 60)
                .background(Color.green.opacity(0.4))
            Text("Bottom trailing")
                .frame(width: 240, height: 60, alignment: .bottomTrailing)
                .background(Color.blue.opacity(0.4))
            Text("This text is far too long to fit in such a narrow frame")
                .frame(width: 120, height: 50)
                .background(Color.red.opacity(0.3))
            Color.purple
                .frame(width: 60, height: 30)
        }
    }
}

#Preview {
    FixedFramesView()
}
