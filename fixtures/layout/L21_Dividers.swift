import SwiftUI

struct DividersView: View {
    var body: some View {
        VStack(spacing: 12) {
            Text("Above")
            Divider()
            Text("Below")
            HStack(spacing: 12) {
                Text("Left")
                Divider()
                Text("Right")
            }
            .frame(height: 40)
            Divider().padding(.horizontal, 40)
        }
        .padding()
    }
}

#Preview {
    DividersView()
}
