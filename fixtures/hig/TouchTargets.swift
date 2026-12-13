import SwiftUI

/// Reported: "Edit" (22 pt high), the "xmark" icon button, the 30 pt tap-gesture star.
/// Not reported: the 44 pt "Large" button, the Toggle (system control), the bordered button
/// (system style), the disabled button.
struct TouchTargetsView: View {
    @State private var on = true

    var body: some View {
        VStack(spacing: 24) {
            Button("Edit") {}.accessibilityIdentifier("edit")
            Button {
            } label: {
                Image(systemName: "xmark")
            }
            Button {
            } label: {
                Text("Large")
                    .frame(minWidth: 44, minHeight: 44)
                    .accessibilityIdentifier("large-label")
            }
            Toggle("Wi-Fi", isOn: $on).accessibilityIdentifier("toggle")
            Button("Bordered") {}
                .buttonStyle(.bordered)
                .accessibilityIdentifier("bordered")
            Image(systemName: "star")
                .frame(width: 30, height: 30)
                .onTapGesture {}
                .accessibilityIdentifier("star")
            Button("Disabled") {}
                .disabled(true)
        }
        .padding()
    }
}

#Preview {
    TouchTargetsView()
}
