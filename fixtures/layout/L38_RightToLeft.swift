import SwiftUI

/// Stage 13b: a right-to-left screen (Arabic): the navigation bar, a list whose rows run from
/// the right with their chevrons pointing left, mirrored controls (the switch is on when its
/// knob is on the left, the slider and the progress bar fill from the right), numbers and
/// dates in Arabic digits, and a left-to-right island that keeps its order.
struct RightToLeftView: View {
    @State private var on = true
    @State private var level = 0.3

    var body: some View {
        NavigationStack {
            List {
                Section("القسم") {
                    HStack {
                        Image(systemName: "star.fill")
                            .accessibilityIdentifier("star")
                        Text("مرحبا")
                            .accessibilityIdentifier("hello")
                        Spacer()
                        Text(1234.5, format: .number)
                            .accessibilityIdentifier("number")
                    }
                    Toggle("تشغيل", isOn: $on)
                        .accessibilityIdentifier("toggle")
                    Slider(value: $level)
                        .accessibilityIdentifier("slider")
                    ProgressView(value: 0.25)
                        .accessibilityIdentifier("progress")
                    NavigationLink("التالي") {
                        Text("التفاصيل")
                    }
                    .accessibilityIdentifier("link")
                }
                Section {
                    HStack {
                        Text("A")
                            .accessibilityIdentifier("ltr-a")
                        Text("B")
                            .accessibilityIdentifier("ltr-b")
                    }
                    .environment(\.layoutDirection, .leftToRight)
                    Text("Leading")
                        .padding(.leading, 30)
                        .accessibilityIdentifier("padded")
                }
            }
            .navigationTitle("العنوان")
        }
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "ar"))
    }
}

/// Stacks and alignments without bars.
struct RightToLeftStacksView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                Color.red.frame(width: 40, height: 40)
                    .accessibilityIdentifier("first")
                Color.green.frame(width: 60, height: 40)
                    .accessibilityIdentifier("second")
            }
            Text("Leading text")
                .accessibilityIdentifier("leading")
            Color.blue.frame(width: 50, height: 20)
                .offset(x: 20)
                .accessibilityIdentifier("offset")
            Text("Trailing")
                .frame(maxWidth: .infinity, alignment: .trailing)
                .accessibilityIdentifier("trailing")
        }
        .padding()
        .environment(\.layoutDirection, .rightToLeft)
    }
}

#Preview("Arabic list") {
    RightToLeftView()
}

#Preview("Stacks") {
    RightToLeftStacksView()
}
