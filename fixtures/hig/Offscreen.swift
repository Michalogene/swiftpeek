import SwiftUI

/// Reported: the fixed-size headline that runs past the right edge. Not reported: the
/// content of the horizontal scroll view, the clipped photo.
struct OffscreenView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text("A headline that is far too wide for this screen")
                .font(.title)
                .fixedSize()
                .frame(width: 360, alignment: .leading)
            ScrollView(.horizontal) {
                HStack {
                    ForEach(0..<12) { i in
                        Text("Scrollable \(i)")
                            .padding()
                    }
                }
            }
            Image(systemName: "photo")
                .resizable()
                .scaledToFill()
                .frame(height: 120)
                .clipped()
        }
        .padding()
    }
}

#Preview {
    OffscreenView()
}
