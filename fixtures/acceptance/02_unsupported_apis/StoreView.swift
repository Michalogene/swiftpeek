import SwiftUI
import UIKit
import MapKit

struct Store {
    let name: String
    let address: String
    let coordinate: CLLocationCoordinate2D
}

struct StoreView: View {
    @State private var favorites = 0
    @State private var copied = false

    let store = Store(
        name: "Corner Café",
        address: "12 Harbour Street, Portsmouth",
        coordinate: CLLocationCoordinate2D(latitude: 50.7989, longitude: -1.0912)
    )

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Image("storefront")
                    .resizable()
                    .scaledToFill()
                    .frame(height: 200)
                    .clipped()

                Text(store.name)
                    .font(.title.bold())
                Text(store.address)
                    .foregroundStyle(.secondary)

                Map(initialPosition: .region(MKCoordinateRegion(
                    center: store.coordinate,
                    span: MKCoordinateSpan(latitudeDelta: 0.01, longitudeDelta: 0.01)
                ))) {
                    Marker(store.name, coordinate: store.coordinate)
                }
                .frame(height: 220)
                .clipShape(RoundedRectangle(cornerRadius: 12))

                Button {
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    favorites += 1
                } label: {
                    Label("Add to favorites", systemImage: "heart.fill")
                }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("favoriteButton")

                Text("Favorited \(favorites) times")
                    .accessibilityIdentifier("favoritesLabel")

                Button(copied ? "Copied" : "Copy address") {
                    UIPasteboard.general.string = store.address
                    copied = true
                }
                .accessibilityIdentifier("copyButton")
            }
            .padding()
        }
        .background(Color(uiColor: .systemGroupedBackground))
    }
}

#Preview {
    StoreView()
}
