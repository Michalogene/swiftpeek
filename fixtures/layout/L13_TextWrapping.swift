import SwiftUI

struct TextWrappingView: View {
    let paragraph = "SwiftPeek lays out text with the bundled Inter font. Long paragraphs wrap at word boundaries and respect the proposed width."

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text(paragraph)
            Text(paragraph)
                .multilineTextAlignment(.center)
            Text(paragraph)
                .multilineTextAlignment(.trailing)
                .frame(width: 220)
            Text(paragraph)
                .lineLimit(2)
                .foregroundStyle(.secondary)
            Text(paragraph)
                .lineLimit(1)
                .font(.footnote)
        }
        .padding()
    }
}

#Preview {
    TextWrappingView()
}
