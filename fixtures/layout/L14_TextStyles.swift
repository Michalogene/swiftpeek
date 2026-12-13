import SwiftUI

struct TextStylesView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Large Title").font(.largeTitle).accessibilityIdentifier("largeTitle")
            Text("Title").font(.title).accessibilityIdentifier("title")
            Text("Title 2").font(.title2).accessibilityIdentifier("title2")
            Text("Title 3").font(.title3).accessibilityIdentifier("title3")
            Text("Headline").font(.headline).accessibilityIdentifier("headline")
            Text("Body").accessibilityIdentifier("body")
            Text("Callout").font(.callout).accessibilityIdentifier("callout")
            Text("Subheadline").font(.subheadline).accessibilityIdentifier("subheadline")
            Text("Footnote").font(.footnote).accessibilityIdentifier("footnote")
            Text("Caption").font(.caption).accessibilityIdentifier("caption")
            Text("Caption 2").font(.caption2).accessibilityIdentifier("caption2")
            Text("Bold italic 20").font(.system(size: 20, weight: .bold)).italic().accessibilityIdentifier("bold-italic-20")
            Text("Ultralight 28").font(.system(size: 28, weight: .ultraLight)).accessibilityIdentifier("ultralight-28")
            Text("Underlined and struck").underline().strikethrough()
            Text("uppercase tracking").textCase(.uppercase).tracking(2).accessibilityIdentifier("tracking")
        }
    }
}

#Preview {
    TextStylesView()
}
