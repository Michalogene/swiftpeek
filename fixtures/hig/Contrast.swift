import SwiftUI

/// Reported: pale gray on white, gray on a white-to-gray gradient (judged by its worst
/// part). Not reported: body text, white on dark blue, the disabled button.
struct ContrastView: View {
    var body: some View {
        VStack(spacing: 16) {
            Text("Readable").accessibilityIdentifier("readable")
            Text("Pale on white")
                .foregroundStyle(Color(white: 0.85))
            Text("White on blue")
                .foregroundStyle(.white)
                .padding()
                .background(Color(red: 0, green: 0.3, blue: 0.7))
                .accessibilityIdentifier("white-on-blue")
            Text("Gray on gradient")
                .foregroundStyle(.gray)
                .padding()
                .background(
                    LinearGradient(colors: [.white, .gray], startPoint: .leading, endPoint: .trailing)
                )
                .accessibilityIdentifier("gray-on-gradient")
            Button("Disabled") {}
                .disabled(true)
        }
    }
}

#Preview {
    ContrastView()
}
