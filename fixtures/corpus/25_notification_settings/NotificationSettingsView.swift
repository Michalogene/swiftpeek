import SwiftUI

enum DigestFrequency: String, CaseIterable, Identifiable {
    case never = "Never"
    case daily = "Daily"
    case weekly = "Weekly"
    var id: String { rawValue }
}

struct NotificationSettingsView: View {
    @State private var allowNotifications = true
    @State private var showPreviews = true
    @State private var sounds = true
    @State private var badges = false
    @State private var digest: DigestFrequency = .daily
    @State private var quietHoursStart = 22
    @AppStorage("mentionsOnly") private var mentionsOnly = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Toggle(isOn: $allowNotifications) {
                        Label("Allow Notifications", systemImage: "bell.badge.fill")
                    }
                } footer: {
                    Text("You can change this later in Settings.")
                }

                if allowNotifications {
                    Section("Alerts") {
                        Toggle("Show Previews", isOn: $showPreviews)
                        Toggle("Sounds", isOn: $sounds)
                        Toggle("Badges", isOn: $badges)
                        Toggle("Mentions Only", isOn: $mentionsOnly)
                    }

                    Section("Summary") {
                        Picker("Digest", selection: $digest) {
                            ForEach(DigestFrequency.allCases) { frequency in
                                Text(frequency.rawValue).tag(frequency)
                            }
                        }
                        Stepper(value: $quietHoursStart, in: 18...23) {
                            LabeledContent("Quiet hours from", value: "\(quietHoursStart):00")
                        }
                    }
                }

                Section {
                    NavigationLink {
                        List {
                            Text("Messages")
                            Text("Calendar")
                            Text("Reminders")
                        }
                        .navigationTitle("Apps")
                    } label: {
                        LabeledContent("Per-App Settings", value: "3")
                    }
                }
            }
            .navigationTitle("Notifications")
            .animation(.default, value: allowNotifications)
        }
    }
}

#Preview {
    NotificationSettingsView()
}
