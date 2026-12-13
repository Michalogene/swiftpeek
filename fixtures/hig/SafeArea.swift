import SwiftUI

/// Reported: the top text pushed under the Dynamic Island, the bottom text pushed under the
/// home indicator. Not reported: the background color that ignores the safe area.
struct SafeAreaView: View {
    var body: some View {
        ZStack {
            Color.blue.ignoresSafeArea()
            VStack {
                Text("Under the island")
                    .font(.headline)
                    .offset(y: -50)
                    .accessibilityIdentifier("under-island")
                Spacer()
                Text("Under the home indicator")
                    .offset(y: 30)
                    .accessibilityIdentifier("under-home-indicator")
            }
        }
    }
}

#Preview {
    SafeAreaView()
}
