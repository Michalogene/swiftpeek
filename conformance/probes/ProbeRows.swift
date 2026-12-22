import SwiftUI

/// Labels, pickers, separators, disabled controls and headers in a list of the default style.
struct ProbeRows: View {
    @State private var on = true
    @State private var status = "Draft"
    @State private var amount = 1800.0

    var body: some View {
        NavigationStack {
            List {
                Section("Default style") {
                    Label("Direct label", systemImage: "star")
                    HStack {
                        Label("Nested", systemImage: "book").font(.caption)
                        Text("after")
                    }
                    Toggle(isOn: $on) { Label("Toggle label", systemImage: "globe") }
                    HStack {
                        Text("INV").monospaced()
                        Picker("Status", selection: $status) {
                            Text("Draft").tag("Draft")
                            Text("Sent").tag("Sent")
                        }
                    }
                    HStack {
                        TextField("Amount", value: $amount, format: .currency(code: "USD"))
                            .textFieldStyle(.roundedBorder)
                        Text("end")
                    }
                    HStack {
                        Rectangle().fill(.red).frame(width: 6)
                        Text("bar in a row")
                    }
                }
                Section {
                    Text("a header of my own")
                } header: {
                    Text("Own header")
                }
            }
            .navigationTitle("Rows")
            .searchable(text: .constant(""))
            .safeAreaInset(edge: .bottom) {
                HStack {
                    Button("Off prominent") {}.buttonStyle(.borderedProminent).disabled(true)
                    Button("Off bordered") {}.buttonStyle(.bordered).disabled(true)
                    Button("Tinted") {}.buttonStyle(.bordered).tint(.orange)
                }
                .frame(maxWidth: .infinity)
                .padding()
                .background(.bar)
            }
        }
    }
}

#Preview {
    ProbeRows()
}
