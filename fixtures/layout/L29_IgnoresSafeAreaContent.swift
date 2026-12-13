import SwiftUI

/// `ignoresSafeArea()` on a container: its children are laid out in the extended frame, so
/// the first text sits under the status bar and the last one at the bottom edge.
struct IgnoresSafeAreaContentView: View {
    var body: some View {
        VStack {
            Text("Under the status bar")
                .accessibilityIdentifier("top")
            Spacer()
            Text("At the bottom edge")
                .accessibilityIdentifier("bottom")
        }
        .frame(maxWidth: .infinity)
        .background(Color.orange.opacity(0.3))
        .accessibilityIdentifier("stack")
        .ignoresSafeArea()
    }
}

#Preview {
    IgnoresSafeAreaContentView()
}
