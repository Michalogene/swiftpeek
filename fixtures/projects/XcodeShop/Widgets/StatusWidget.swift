import SwiftUI

/// A file of the widget extension's synchronized folder.
struct StatusWidget: View {
    var body: some View {
        Label("All systems go", systemImage: "checkmark.circle.fill")
            .padding()
    }
}

#Preview {
    StatusWidget()
}
