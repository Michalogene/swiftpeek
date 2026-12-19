import SwiftUI

enum AppTheme: String, CaseIterable, Identifiable {
    case system = "System"
    case light = "Light"
    case dark = "Dark"

    var id: String { rawValue }

    var colorScheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }
}

enum SettingsRoute: Hashable {
    case account
    case notifications
    case appearance
    case privacy
    case about
}

struct SettingsScreen: View {
    @AppStorage("theme") private var theme: AppTheme = .system
    @AppStorage("username") private var username = "Maya Lindqvist"
    @AppStorage("email") private var email = "maya@example.com"
    @AppStorage("notificationsEnabled") private var notificationsEnabled = true
    @AppStorage("weeklyDigestHour") private var digestHour = 9
    @AppStorage("fontScale") private var fontScale = 1.0
    @AppStorage("analyticsOptIn") private var analyticsOptIn = false
    @State private var path: [SettingsRoute] = []
    @State private var isConfirmingSignOut = false

    var body: some View {
        NavigationStack(path: $path) {
            Form {
                Section {
                    NavigationLink(value: SettingsRoute.account) {
                        profileRow
                    }
                }
                Section("Preferences") {
                    NavigationLink(value: SettingsRoute.notifications) {
                        Label("Notifications", systemImage: "bell.badge")
                    }
                    NavigationLink(value: SettingsRoute.appearance) {
                        Label("Appearance", systemImage: "paintbrush")
                            .badge(theme.rawValue)
                    }
                }
                Section("Privacy") {
                    Toggle("Share anonymous usage", isOn: $analyticsOptIn)
                    NavigationLink(value: SettingsRoute.privacy) {
                        Label("Data & Privacy", systemImage: "hand.raised")
                    }
                }
                Section {
                    NavigationLink(value: SettingsRoute.about) {
                        Label("About", systemImage: "info.circle")
                    }
                    LabeledContent("Version", value: "4.2.1 (318)")
                }
                Section {
                    Button("Sign out", role: .destructive) {
                        isConfirmingSignOut = true
                    }
                }
            }
            .navigationTitle("Settings")
            .navigationDestination(for: SettingsRoute.self) { route in
                destination(for: route)
            }
            .confirmationDialog(
                "Sign out of Tidewater?",
                isPresented: $isConfirmingSignOut,
                titleVisibility: .visible
            ) {
                Button("Sign out", role: .destructive) {
                    path.removeAll()
                }
                Button("Cancel", role: .cancel) {}
            }
        }
        .preferredColorScheme(theme.colorScheme)
    }

    private var profileRow: some View {
        HStack(spacing: 14) {
            Text(initials)
                .font(.title3.bold())
                .foregroundStyle(.white)
                .frame(width: 56, height: 56)
                .background(
                    LinearGradient(colors: [.teal, .indigo], startPoint: .topLeading, endPoint: .bottomTrailing),
                    in: Circle()
                )
            VStack(alignment: .leading, spacing: 2) {
                Text(username)
                    .font(.headline)
                Text(email)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 4)
    }

    private var initials: String {
        username
            .split(separator: " ")
            .compactMap(\.first)
            .map { String($0) }
            .joined()
    }

    @ViewBuilder
    private func destination(for route: SettingsRoute) -> some View {
        switch route {
        case .account:
            AccountSettings(username: $username, email: $email)
        case .notifications:
            NotificationSettings(enabled: $notificationsEnabled, digestHour: $digestHour)
        case .appearance:
            AppearanceSettings(theme: $theme, fontScale: $fontScale)
        case .privacy:
            PrivacySettings()
        case .about:
            AboutSettings()
        }
    }
}

private struct AccountSettings: View {
    @Binding var username: String
    @Binding var email: String

    var body: some View {
        Form {
            Section("Profile") {
                TextField("Name", text: $username)
                    .textContentType(.name)
                TextField("Email", text: $email)
                    .textContentType(.emailAddress)
                    .keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never)
            }
            Section("Account") {
                NavigationLink("Manage devices") {
                    DevicesList()
                }
            }
        }
        .navigationTitle("Account")
    }
}

private struct DevicesList: View {
    private let devices = ["iPhone 16 Pro", "iPad Air", "MacBook Pro"]

    var body: some View {
        List(devices, id: \.self) { device in
            Label(device, systemImage: device.hasPrefix("Mac") ? "laptopcomputer" : "iphone")
        }
        .navigationTitle("Devices")
    }
}

private struct NotificationSettings: View {
    @Binding var enabled: Bool
    @Binding var digestHour: Int

    var body: some View {
        Form {
            Section {
                Toggle("Allow notifications", isOn: $enabled)
            } footer: {
                Text("You can change which alerts appear in Notification Center.")
            }
            Section("Weekly digest") {
                Stepper("Send at \(hourLabel)", value: $digestHour, in: 5...11)
                    .disabled(!enabled)
            }
        }
        .navigationTitle("Notifications")
    }

    private var hourLabel: String {
        Calendar.current.date(bySettingHour: digestHour, minute: 0, second: 0, of: .now)?
            .formatted(date: .omitted, time: .shortened) ?? "\(digestHour):00"
    }
}

private struct AppearanceSettings: View {
    @Binding var theme: AppTheme
    @Binding var fontScale: Double

    var body: some View {
        Form {
            Section("Theme") {
                Picker("Theme", selection: $theme) {
                    ForEach(AppTheme.allCases) { option in
                        Text(option.rawValue).tag(option)
                    }
                }
                .pickerStyle(.inline)
                .labelsHidden()
            }
            Section("Text size") {
                Slider(value: $fontScale, in: 0.85...1.3, step: 0.05) {
                    Text("Scale")
                } minimumValueLabel: {
                    Text("A").font(.caption)
                } maximumValueLabel: {
                    Text("A").font(.title)
                }
                Text("The quick brown fox jumps over the lazy dog.")
                    .font(.system(size: 17 * fontScale))
            }
        }
        .navigationTitle("Appearance")
    }
}

private struct PrivacySettings: View {
    @AppStorage("iCloudSync") private var iCloudSync = true
    @AppStorage("biometricLock") private var biometricLock = false

    var body: some View {
        Form {
            Section {
                Toggle("Sync with iCloud", isOn: $iCloudSync)
                Toggle("Require Face ID to open", isOn: $biometricLock)
            } footer: {
                Text("Data is encrypted on device before it is synced.")
            }
            Section {
                NavigationLink("Export my data") {
                    ExportDataView()
                }
            }
        }
        .navigationTitle("Data & Privacy")
    }
}

private struct ExportDataView: View {
    var body: some View {
        ContentUnavailableView(
            "Export ready in 24 hours",
            systemImage: "square.and.arrow.up",
            description: Text("We'll notify you when your archive is ready to download.")
        )
        .navigationTitle("Export")
    }
}

private struct AboutSettings: View {
    var body: some View {
        List {
            Section {
                LabeledContent("App", value: "Tidewater")
                LabeledContent("Build", value: "318")
                LabeledContent("Last update", value: "Dec 4, 2026")
            }
            Section("Legal") {
                Link("Terms of Service", destination: URL(string: "https://example.com/terms")!)
                Link("Privacy Policy", destination: URL(string: "https://example.com/privacy")!)
            }
        }
        .navigationTitle("About")
    }
}

#Preview {
    SettingsScreen()
}

#Preview("Dark") {
    SettingsScreen()
        .preferredColorScheme(.dark)
}
