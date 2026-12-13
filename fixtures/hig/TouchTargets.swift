import SwiftUI

/// Reported: "Edit" (22 pt high), the "xmark" icon button, the 30 pt tap-gesture star.
/// Not reported: the 44 pt "Large" button, the Toggle (system control), the bordered button
/// (system style), the disabled button.
struct TouchTargetsView: View {
    @State private var on = true

    var body: some View {
        VStack(spacing: 24) {
            Button("Edit") {}
            Button {
            } label: {
                Image(systemName: "xmark")
            }
            Button {
            } label: {
                Text("Large")
                    .frame(minWidth: 44, minHeight: 44)
            }
            Toggle("Wi-Fi", isOn: $on)
            Button("Bordered") {}
                .buttonStyle(.bordered)
            Image(systemName: "star")
                .frame(width: 30, height: 30)
                .onTapGesture {}
            Button("Disabled") {}
                .disabled(true)
        }
        .padding()
    }
}

#Preview {
    TouchTargetsView()
}
