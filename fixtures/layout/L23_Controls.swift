import SwiftUI

struct ControlsView: View {
    @State private var volume = 0.6
    @State private var count = 3
    @State private var mode = 1
    @State private var wifi = true

    var body: some View {
        VStack(spacing: 16) {
            Picker("Mode", selection: $mode) {
                Text("Day").tag(0)
                Text("Week").tag(1)
                Text("Month").tag(2)
            }
            .pickerStyle(.segmented)
            .accessibilityIdentifier("segmented")
            Slider(value: $volume).accessibilityIdentifier("slider")
            Stepper("Count: \(count)", value: $count, in: 0...5).accessibilityIdentifier("stepper")
            Toggle("Wi-Fi", isOn: $wifi).accessibilityIdentifier("toggle")
            ProgressView(value: 0.3).accessibilityIdentifier("linear-progress")
            ProgressView().accessibilityIdentifier("spinner")
            HStack(spacing: 24) {
                Gauge(value: 0.7) {
                    Text("CPU")
                } currentValueLabel: {
                    Text("70")
                }
                .gaugeStyle(.accessoryCircularCapacity)
                .accessibilityIdentifier("gauge")
                Button("Bordered") {}
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("bordered")
                Button("Go") {}
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                    .accessibilityIdentifier("prominent-small")
            }
        }
        .padding()
    }
}

#Preview {
    ControlsView()
}
