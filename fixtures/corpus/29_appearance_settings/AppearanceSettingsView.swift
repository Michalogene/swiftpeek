import SwiftUI

enum AppTheme: String, CaseIterable, Identifiable {
    case system = "System"
    case light = "Light"
    case dark = "Dark"
    var id: String { rawValue }
}

struct AccentSwatch: View {
    let color: Color
    let selected: Bool

    var body: some View {
        Circle()
            .fill(color)
            .frame(width: 30, height: 30)
            .overlay {
                if selected {
                    Image(systemName: "checkmark")
                        .font(.caption.bold())
                        .foregroundStyle(.white)
                }
            }
            .overlay(Circle().stroke(.primary.opacity(selected ? 0.3 : 0), lineWidth: 2).padding(-4))
    }
}

struct AppearanceSettingsView: View {
    @AppStorage("theme") private var theme = AppTheme.system.rawValue
    @AppStorage("textScale") private var textScale = 1.0
    @AppStorage("accentIndex") private var accentIndex = 0
    @AppStorage("boldText") private var boldText = false
    @Environment(\.colorScheme) private var colorScheme

    private let accents: [Color] = [.blue, .purple, .pink, .orange, .green]

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Picker("Theme", selection: $theme) {
                        ForEach(AppTheme.allCases) { option in
                            Text(option.rawValue).tag(option.rawValue)
                        }
                    }
                    .pickerStyle(.segmented)
                } header: {
                    Text("Theme")
                } footer: {
                    Text("Currently showing the \(colorScheme == .dark ? "dark" : "light") appearance.")
                }

                Section("Accent Color") {
                    HStack(spacing: 18) {
                        ForEach(accents.indices, id: \.self) { index in
                            AccentSwatch(color: accents[index], selected: index == accentIndex)
                                .onTapGesture { accentIndex = index }
                        }
                    }
                    .padding(.vertical, 6)
                }

                Section("Text") {
                    VStack(alignment: .leading) {
                        HStack {
                            Image(systemName: "textformat.size.smaller")
                            Slider(value: $textScale, in: 0.8...1.4, step: 0.1)
                            Image(systemName: "textformat.size.larger")
                        }
                        Text("The quick brown fox jumps over the lazy dog.")
                            .font(.system(size: 17 * textScale, weight: boldText ? .bold : .regular))
                            .foregroundStyle(accents[accentIndex])
                    }
                    Toggle("Bold Text", isOn: $boldText)
                }
            }
            .navigationTitle("Appearance")
        }
    }
}

#Preview("Light") {
    AppearanceSettingsView()
}

#Preview("Dark") {
    AppearanceSettingsView()
        .preferredColorScheme(.dark)
}
