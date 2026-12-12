import SwiftUI

struct ImageAssetView: View {
    var body: some View {
        VStack(spacing: 20) {
            Image("checker")
            Image("checker")
                .resizable()
                .frame(width: 160, height: 160)
            Image("checker")
                .resizable()
                .scaledToFit()
                .frame(width: 200, height: 80)
                .background(Color.gray.opacity(0.2))
        }
    }
}

#Preview {
    ImageAssetView()
}
