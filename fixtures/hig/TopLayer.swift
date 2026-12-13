import SwiftUI

/// A sheet over a screen: only the sheet's content is checked ("Behind" is covered).
struct TopLayerView: View {
    @State private var shown = true

    var body: some View {
        VStack {
            Button("Behind") {}
                .font(.caption)
        }
        .sheet(isPresented: $shown) {
            Button("Sheet tiny") {}
                .font(.caption)
                .accessibilityIdentifier("sheet-button")
        }
    }
}

#Preview {
    TopLayerView()
}
