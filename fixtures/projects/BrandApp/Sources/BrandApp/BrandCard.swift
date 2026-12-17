import SwiftUI

/// A card drawn only with the project's resources: color sets, SVG / PDF / PNG image sets,
/// the generated asset symbols and the "Peek Test" fonts.
struct BrandCard: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 12) {
                Image(.logo)
                    .resizable()
                    .frame(width: 56, height: 56)
                VStack(alignment: .leading, spacing: 4) {
                    Text("PEEK BRAND")
                        .font(.custom("PeekTest-Bold", size: 24))
                        .foregroundStyle(Color("BrandPrimary"))
                    Text("Custom fonts 42")
                        .font(.custom("Peek Test", size: 15, relativeTo: .subheadline))
                        .foregroundStyle(.brandAccent)
                }
            }
            HStack(spacing: 12) {
                Image("Icons/star")
                    .foregroundStyle(Color(.brandPrimary))
                Image("Icons/star")
                    .renderingMode(.original)
                Image("badge")
                Image("hero")
            }
            Text("Asset colors")
                .padding(8)
                .background(Color(.surface))
                .foregroundStyle(Color.highlight)
            Image("photo")
                .frame(width: 60, height: 30)
            Text("Avenir stands in").font(.custom("Avenir-Heavy", size: 17))
            Text("Unknown font").font(.custom("NoSuchFont", size: 17))
            Color("NoSuchColor").frame(height: 8)
        }
        .padding()
    }
}

#Preview {
    BrandCard()
}
