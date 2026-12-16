import SwiftUI

/// Stage 13c: one-line texts from 11 to 56 pt in three weights, so that the harness records
/// SF Pro advance widths next to Inter's (a tracking calibration table for the bundled font).
struct TextWidthsView: View {
    let weight: Font.Weight
    let prefix: String

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Hamburg 42")
                .font(.system(size: 11, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)11")
            Text("Hamburg 42")
                .font(.system(size: 12, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)12")
            Text("Hamburg 42")
                .font(.system(size: 13, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)13")
            Text("Hamburg 42")
                .font(.system(size: 15, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)15")
            Text("Hamburg 42")
                .font(.system(size: 17, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)17")
            Text("Hamburg 42")
                .font(.system(size: 20, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)20")
            Text("Hamburg 42")
                .font(.system(size: 22, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)22")
            Text("Hamburg 42")
                .font(.system(size: 24, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)24")
            Text("Hamburg 42")
                .font(.system(size: 28, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)28")
            Text("Hamburg 42")
                .font(.system(size: 34, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)34")
            Text("Hamburg 42")
                .font(.system(size: 40, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)40")
            Text("Hamburg 42")
                .font(.system(size: 48, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)48")
            Text("Hamburg 42")
                .font(.system(size: 56, weight: weight))
                .fixedSize()
                .accessibilityIdentifier("\(prefix)56")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal)
    }
}

#Preview("Regular") {
    TextWidthsView(weight: .regular, prefix: "r")
}

#Preview("Semibold") {
    TextWidthsView(weight: .semibold, prefix: "s")
}

#Preview("Bold") {
    TextWidthsView(weight: .bold, prefix: "b")
}
