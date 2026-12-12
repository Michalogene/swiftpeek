import SwiftUI

struct DarkCardView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Dark mode")
                .font(.title2.bold())
            Text("System colors adapt to the color scheme.")
                .foregroundStyle(.secondary)
            Divider()
            HStack {
                Text("Accent")
                Spacer()
                Text("Blue").foregroundStyle(.blue)
            }
        }
        .padding()
        .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 16))
        .padding()
    }
}

#Preview {
    DarkCardView()
}
