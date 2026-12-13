import SwiftUI

struct SystemColorsView: View {
    let colors: [Color] = [.red, .orange, .yellow, .green, .mint, .teal, .cyan,
                           .blue, .indigo, .purple, .pink, .brown, .gray, .black]

    var body: some View {
        VStack(spacing: 4) {
            ForEach(0..<colors.count, id: \.self) { i in
                colors[i]
                    .frame(height: 24)
                    .accessibilityIdentifier("color-\(i)")
                    .overlay(alignment: .leading) {
                        Text("\(i)").font(.caption).foregroundStyle(.white).padding(.leading, 8)
                    }
            }
            Color.primary.frame(height: 12)
            Color.secondary.frame(height: 12).accessibilityIdentifier("secondary")
        }
        .padding()
    }
}

#Preview {
    SystemColorsView()
}
