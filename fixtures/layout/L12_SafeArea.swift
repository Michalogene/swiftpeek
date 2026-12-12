import SwiftUI

struct SafeAreaView: View {
    var body: some View {
        ZStack {
            Color.blue.ignoresSafeArea()
            VStack {
                Text("Top of the safe area")
                    .foregroundStyle(.white)
                Spacer()
                Text("Bottom of the safe area")
                    .foregroundStyle(.white)
            }
            .frame(maxWidth: .infinity)
            .background(Color.white.opacity(0.15))
        }
    }
}

#Preview {
    SafeAreaView()
}
