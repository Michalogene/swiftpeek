import SwiftUI
import MapKit

struct PlaceholderView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Unsupported views keep their modifiers")
                .font(.headline)
                .accessibilityIdentifier("headline")
            Map()
                .frame(height: 220)
                .clipShape(RoundedRectangle(cornerRadius: 12))
                .accessibilityIdentifier("map")
            Image("missing-photo")
                .resizable()
                .frame(width: 120, height: 80)
                .accessibilityIdentifier("missing-image")
        }
        .padding()
    }
}

#Preview {
    PlaceholderView()
}
