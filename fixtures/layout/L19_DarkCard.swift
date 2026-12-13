import SwiftUI

struct DarkCardView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Dark mode")
                .font(.title2.bold())
                .accessibilityIdentifier("title")
            Text("System colors adapt to the color scheme.")
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("subtitle")
            Divider()
            HStack {
                Text("Accent")
                Spacer()
                Text("Blue").foregroundStyle(.blue).accessibilityIdentifier("value")
            }
        }
        .padding()
        .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 16))
        .accessibilityIdentifier("card")
        .padding()
    }
}

#Preview {
    DarkCardView()
}
