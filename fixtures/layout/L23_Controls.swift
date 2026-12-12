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
            Slider(value: $volume)
            Stepper("Count: \(count)", value: $count, in: 0...5)
            Toggle("Wi-Fi", isOn: $wifi)
            ProgressView(value: 0.3)
            ProgressView()
            HStack(spacing: 24) {
                Gauge(value: 0.7) {
                    Text("CPU")
                } currentValueLabel: {
                    Text("70")
                }
                .gaugeStyle(.accessoryCircularCapacity)
                Button("Bordered") {}
                    .buttonStyle(.bordered)
                Button("Go") {}
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
            }
        }
        .padding()
    }
}

#Preview {
    ControlsView()
}
