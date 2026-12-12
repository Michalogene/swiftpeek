import SwiftUI

struct HStackSpacerView: View {
    var body: some View {
        VStack(spacing: 16) {
            HStack {
                Text("Left")
                Spacer()
                Text("Right")
            }
            .background(Color.orange.opacity(0.3))

            HStack {
                Spacer()
                Text("Centered by two spacers")
                Spacer()
            }
            .background(Color.mint.opacity(0.3))

            HStack(spacing: 0) {
                Color.red.frame(width: 40, height: 40)
                Spacer(minLength: 100)
                Color.blue.frame(width: 40, height: 40)
            }
            .frame(width: 200)
            .background(Color.gray.opacity(0.2))

            Spacer()
            Text("Pushed to the bottom")
        }
        .padding()
    }
}

#Preview {
    HStackSpacerView()
}
