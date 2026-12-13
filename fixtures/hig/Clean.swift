import SwiftUI

/// A screen that follows the HIG: no finding in light or dark.
struct CleanView: View {
    @State private var name = ""
    @State private var notifications = true

    var body: some View {
        NavigationStack {
            List {
                Section("Account") {
                    TextField("Name", text: $name).accessibilityIdentifier("name-field")
                    Toggle("Notifications", isOn: $notifications).accessibilityIdentifier("notifications")
                    NavigationLink("Privacy") {
                        Text("Privacy")
                    }
                }
                Section {
                    Button("Sign Out", role: .destructive) {}.accessibilityIdentifier("sign-out")
                } footer: {
                    Text("You can sign in again at any time.").accessibilityIdentifier("footer")
                }
            }
            .navigationTitle("Settings")
        }
    }
}

#Preview {
    CleanView()
}
