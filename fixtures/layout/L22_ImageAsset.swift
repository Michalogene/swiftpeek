import SwiftUI

struct ImageAssetView: View {
    var body: some View {
        VStack(spacing: 20) {
            Image("checker")
                .accessibilityIdentifier("natural")
            Image("checker")
                .resizable()
                .frame(width: 160, height: 160)
                .accessibilityIdentifier("resized")
            Image("checker")
                .resizable()
                .scaledToFit()
                .frame(width: 200, height: 80)
                .background(Color.gray.opacity(0.2))
                .accessibilityIdentifier("fit")
        }
    }
}

#Preview {
    ImageAssetView()
}
