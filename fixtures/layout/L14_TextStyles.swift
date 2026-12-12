import SwiftUI

struct TextStylesView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Large Title").font(.largeTitle)
            Text("Title").font(.title)
            Text("Title 2").font(.title2)
            Text("Title 3").font(.title3)
            Text("Headline").font(.headline)
            Text("Body")
            Text("Callout").font(.callout)
            Text("Subheadline").font(.subheadline)
            Text("Footnote").font(.footnote)
            Text("Caption").font(.caption)
            Text("Caption 2").font(.caption2)
            Text("Bold italic 20").font(.system(size: 20, weight: .bold)).italic()
            Text("Ultralight 28").font(.system(size: 28, weight: .ultraLight))
            Text("Underlined and struck").underline().strikethrough()
            Text("uppercase tracking").textCase(.uppercase).tracking(2)
        }
    }
}

#Preview {
    TextStylesView()
}
