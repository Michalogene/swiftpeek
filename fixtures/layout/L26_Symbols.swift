import SwiftUI

struct SymbolsView: View {
    let names = ["house", "house.fill", "magnifyingglass", "heart", "heart.fill", "star.fill",
                 "gearshape", "person.crop.circle", "bell.badge", "trash", "square.and.arrow.up",
                 "chevron.right", "plus.circle.fill", "checkmark.circle.fill", "xmark",
                 "calendar", "cloud.sun.rain", "cart", "bolt.fill", "not.a.real.symbol"]

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 5), spacing: 14) {
                ForEach(names, id: \.self) { name in
                    Image(systemName: name)
                        .font(.title2)
                }
            }
            HStack(spacing: 16) {
                Image(systemName: "heart").font(.title.weight(.bold)).accessibilityIdentifier("heart-bold")
                Image(systemName: "heart").font(.title.weight(.ultraLight))
                Image(systemName: "checkmark.seal.fill")
                    .font(.largeTitle)
                    .foregroundStyle(.white, .blue)
                    .accessibilityIdentifier("seal")
                Image(systemName: "star.fill").foregroundStyle(.yellow).imageScale(.large).accessibilityIdentifier("star-large")
            }
        }
        .padding()
    }
}

#Preview {
    SymbolsView()
}
