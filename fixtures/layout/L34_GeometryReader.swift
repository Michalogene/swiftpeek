import SwiftUI

/// Stage 12: `GeometryReader` takes the space it is offered, puts its content at the top
/// leading corner, and its proxy reports its size and frames; `position` centres a view on a
/// point.
struct GeometryFixtureView: View {
    var body: some View {
        VStack(spacing: 16) {
            GeometryReader { proxy in
                Color.blue
                    .frame(width: proxy.size.width / 2, height: 40)
                    .accessibilityIdentifier("half")
            }
            .frame(height: 60)
            .accessibilityIdentifier("reader")

            GeometryReader { proxy in
                Circle()
                    .fill(.orange)
                    .frame(width: 80, height: 80)
                    .position(
                        x: proxy.frame(in: .local).midX,
                        y: proxy.frame(in: .local).midY
                    )
                    .accessibilityIdentifier("centered")
            }
            .frame(height: 120)
            .accessibilityIdentifier("local-reader")

            GeometryReader { proxy in
                Text(proxy.frame(in: .global).minY > 0 ? "Below the top" : "At the top")
                    .accessibilityIdentifier("global-text")
            }
            .frame(height: 30)

            Text("Below")
                .accessibilityIdentifier("below")
        }
        .padding()
    }
}

#Preview {
    GeometryFixtureView()
}
