import SwiftUI

struct BaselinesView: View {
    var body: some View {
        VStack(spacing: 24) {
            HStack(alignment: .firstTextBaseline) {
                Text("42").font(.system(size: 56, weight: .bold))
                Text("points").font(.title3)
                Text("today").font(.caption)
            }
            .background(Color.yellow.opacity(0.3))
            HStack(alignment: .top) {
                Text("Top").font(.largeTitle)
                Text("aligned").font(.footnote)
            }
            .background(Color.green.opacity(0.3))
            HStack(alignment: .bottom) {
                Text("Bottom").font(.largeTitle)
                Text("aligned").font(.footnote)
            }
            .background(Color.blue.opacity(0.3))
            HStack(alignment: .lastTextBaseline) {
                Text("Two lines\nof text").font(.title)
                Text("last").font(.caption)
            }
            .background(Color.pink.opacity(0.3))
        }
    }
}

#Preview {
    BaselinesView()
}
