import SwiftUI

struct ZStackAlignmentView: View {
    var body: some View {
        VStack(spacing: 32) {
            ZStack(alignment: .bottomTrailing) {
                Rectangle()
                    .fill(Color.indigo)
                    .frame(width: 200, height: 140)
                    .accessibilityIdentifier("indigo")
                Circle()
                    .fill(Color.yellow)
                    .frame(width: 50, height: 50)
                    .accessibilityIdentifier("yellow")
            }

            ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: 12)
                    .fill(Color.teal)
                    .frame(width: 200, height: 100)
                    .accessibilityIdentifier("teal")
                Text("Top leading")
                    .foregroundStyle(.white)
                    .padding(8)
                    .accessibilityIdentifier("top-leading")
            }

            ZStack {
                Circle().fill(Color.pink).frame(width: 120, height: 120).accessibilityIdentifier("pink")
                Text("Center").font(.headline).foregroundColor(.white).accessibilityIdentifier("center")
            }
        }
    }
}

#Preview {
    ZStackAlignmentView()
}
