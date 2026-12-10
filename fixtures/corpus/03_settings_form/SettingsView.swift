import SwiftUI

struct SettingsView: View {
    enum Appearance: String, CaseIterable, Identifiable {
        case system = "System"
        case light = "Light"
        case dark = "Dark"

        var id: Self { self }
    }

    @State private var notificationsOn = true
    @State private var soundsOn = false
    @State private var appearance: Appearance = .system
    @State private var fontSize = 17.0
    @State private var backupsToKeep = 3
    @AppStorage("username") private var username = "Taylor"

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    HStack(spacing: 14) {
                        Image(systemName: "person.crop.circle.fill")
                            .font(.system(size: 52))
                            .foregroundStyle(.gray)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(username)
                                .font(.title3.weight(.semibold))
                            Text("Apple Account, iCloud and more")
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding(.vertical, 4)
                }

                Section("Notifications") {
                    Toggle("Allow Notifications", isOn: $notificationsOn)
                    Toggle("Sounds", isOn: $soundsOn)
                        .disabled(!notificationsOn)
                }

                Section {
                    Picker("Appearance", selection: $appearance) {
                        ForEach(Appearance.allCases) { option in
                            Text(option.rawValue).tag(option)
                        }
                    }
                    VStack(alignment: .leading) {
                        LabeledContent("Text Size", value: "\(Int(fontSize)) pt")
                        Slider(value: $fontSize, in: 12...28, step: 1)
                    }
                } header: {
                    Text("Display")
                } footer: {
                    Text("Text size applies to apps that support Dynamic Type.")
                }

                Section("Storage") {
                    Stepper("Keep \(backupsToKeep) backups", value: $backupsToKeep, in: 1...10)
                    NavigationLink("Manage Storage") {
                        Text("Storage details")
                            .navigationTitle("Storage")
                    }
                    LabeledContent("Used", value: "12.4 GB of 50 GB")
                }

                Section {
                    Button("Sign Out", role: .destructive) {}
                }
            }
            .navigationTitle("Settings")
        }
    }
}

#Preview {
    SettingsView()
}
