import SwiftUI

/// Reported: "Subtitle" drawn over "Title", the "Right" button's hit area over "Left".
/// Not reported: the same word drawn twice as an echo effect.
struct OverlapView: View {
    var body: some View {
        VStack(spacing: 40) {
            ZStack {
                Text("Title").accessibilityIdentifier("title")
                Text("Subtitle")
                    .offset(y: 6)
                    .accessibilityIdentifier("subtitle")
            }
            HStack(spacing: 0) {
                Button {
                } label: {
                    Text("Left")
                        .frame(width: 80, height: 44)
                }
                Button {
                } label: {
                    Text("Right")
                        .frame(width: 80, height: 44)
                }
                .offset(x: -20)
                .accessibilityIdentifier("right-button")
            }
            ZStack {
                Text("Echo")
                    .foregroundStyle(.gray)
                    .offset(x: 1, y: 1)
                Text("Echo")
            }
        }
    }
}

#Preview {
    OverlapView()
}
