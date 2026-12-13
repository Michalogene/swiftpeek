import SwiftUI

struct SafeAreaView: View {
    var body: some View {
        ZStack {
            Color.blue.ignoresSafeArea()
                .accessibilityIdentifier("background")
            VStack {
                Text("Top of the safe area")
                    .foregroundStyle(.white)
                    .accessibilityIdentifier("top")
                Spacer()
                Text("Bottom of the safe area")
                    .foregroundStyle(.white)
                    .accessibilityIdentifier("bottom")
            }
            .frame(maxWidth: .infinity)
            .background(Color.white.opacity(0.15))
            .accessibilityIdentifier("stack")
        }
    }
}

#Preview {
    SafeAreaView()
}
