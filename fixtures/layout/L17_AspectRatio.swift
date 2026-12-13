import SwiftUI

struct AspectRatioView: View {
    var body: some View {
        VStack(spacing: 16) {
            Color.orange
                .aspectRatio(16 / 9, contentMode: .fit)
                .accessibilityIdentifier("fit-16-9")
            Color.teal
                .aspectRatio(1, contentMode: .fit)
                .frame(height: 120)
                .accessibilityIdentifier("fit-square")
            Circle()
                .fill(Color.purple)
                .scaledToFit()
                .frame(width: 200, height: 80)
                .background(Color.gray.opacity(0.2))
                .accessibilityIdentifier("circle-fit")
            Rectangle()
                .fill(Color.green)
                .aspectRatio(2, contentMode: .fill)
                .frame(width: 100, height: 100)
                .clipped()
                .accessibilityIdentifier("fill-clipped")
        }
        .padding()
    }
}

#Preview {
    AspectRatioView()
}
