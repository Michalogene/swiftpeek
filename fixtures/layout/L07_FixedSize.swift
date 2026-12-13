import SwiftUI

struct FixedSizeView: View {
    let long = "A sentence long enough to need wrapping in a narrow column."

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(long)
                .frame(width: 160)
                .background(Color.yellow.opacity(0.3))
                .accessibilityIdentifier("wrapped")
            Text(long)
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: 160, height: 40)
                .background(Color.green.opacity(0.3))
                .accessibilityIdentifier("fixed-vertical")
            HStack {
                Text("Fixed").fixedSize().accessibilityIdentifier("fixed")
                Text(long)
            }
            .frame(width: 220)
            .background(Color.blue.opacity(0.2))
            .accessibilityIdentifier("hstack")
        }
    }
}

#Preview {
    FixedSizeView()
}
