import SwiftUI

/// A screen that follows the HIG: no finding in light or dark.
struct CleanView: View {
    @State private var name = ""
    @State private var notifications = true

    var body: some View {
        NavigationStack {
            List {
                Section("Account") {
                    TextField("Name", text: $name)
                    Toggle("Notifications", isOn: $notifications)
                    NavigationLink("Privacy") {
                        Text("Privacy")
                    }
                }
                Section {
                    Button("Sign Out", role: .destructive) {}
                } footer: {
                    Text("You can sign in again at any time.")
                }
            }
            .navigationTitle("Settings")
        }
    }
}

#Preview {
    CleanView()
}
