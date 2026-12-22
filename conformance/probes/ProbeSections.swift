import SwiftUI

/// What do modifiers on a whole `Section` do?
struct ProbeSections: View {
    @State private var on = true
    var body: some View {
        Form {
            Section {
                Text("disabled text")
                Toggle("disabled toggle", isOn: $on)
                Button("disabled button") {}
            } header: {
                Text("Disabled header")
            } footer: {
                Text("Disabled footer")
            }
            .disabled(true)
            Section {
                Text("row one")
                Text("row two")
            } header: {
                Text("Row background header")
            }
            .listRowBackground(Color.yellow)
            Section {
                Text("row one")
                Toggle("red tint", isOn: $on)
            } header: {
                Text("Font and tint header")
            } footer: {
                Text("Font and tint footer")
            }
            .font(.caption)
            .tint(.red)
            Section("Prominent") {
                Text("row one")
            }
            .headerProminence(.increased)
            Section("Opacity and foreground") {
                Text("row one")
                Text("row two")
            }
            .foregroundStyle(.green)
            .opacity(0.5)
        }
    }
}

#Preview {
    ProbeSections()
}
