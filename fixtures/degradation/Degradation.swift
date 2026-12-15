import SwiftUI
import SwiftData
import MapKit
import PhotosUI
import AVKit
import UIKit

@Model
final class Trip {
    var name: String
    var days: Int
    init(name: String, days: Int) {
        self.name = name
        self.days = days
    }
}

struct Sale: Identifiable {
    let id = UUID()
    let month: String
    let amount: Double
}

struct FaultyRow: View {
    let items: [String]
    var body: some View {
        Text(items[5])
    }
}

struct Spinning: View {
    var forever: Int {
        var i = 0
        while true { i += 1 }
        return i
    }
    var body: some View {
        Text("Count \(forever)")
    }
}

struct DegradationView: View {
    @Query var trips: [Trip]
    @State private var picked: PhotosPickerItem?
    @State private var taps = 0
    let sales = [Sale(month: "Jan", amount: 3), Sale(month: "Feb", amount: 5)]
    let nothing: String? = nil

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                Text("Degradation").font(.largeTitle.bold())
                Map()
                    // A stubbed MapKit view (Swift Charts are drawn since Stage 12b, see
                    // corpus 20 and 32).
                    .frame(height: 120)
                PhotosPicker("Pick a photo", selection: $picked)
                Image(uiImage: UIImage(named: "avatar")!)
                Image("missing-banner")
                VideoPlayer(player: AVPlayer(url: URL(string: "https://example.com/a.mp4")!))
                    .frame(height: 100)
                MysteryView(title: "Unknown")
                Text("Glow").neonGlow(radius: 4)
                FaultyRow(items: ["a"])
                Spinning()
                Text(nothing!)
                Text("Trips: \(trips.count)")
                Button("Tap me") { taps += 1 }
                    .accessibilityIdentifier("tapMe")
                Text("Taps: \(taps)")
                    .accessibilityIdentifier("tapsLabel")
            }
            .padding()
        }
    }
}

#Preview {
    DegradationView()
        .modelContainer(for: Trip.self, inMemory: true)
}
