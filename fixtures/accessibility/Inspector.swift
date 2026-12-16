import SwiftUI

/// The accessibility inspector fixture (Stage 13b): labels, values, hints, traits, hidden
/// views and combined elements, plus the issues the inspector reports.
struct InspectorView: View {
    @State private var volume = 0.5
    @State private var on = true

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 16) {
                Text("Settings")
                    .font(.title)
                    .accessibilityAddTraits(.isHeader)
                    .accessibilityIdentifier("title")
                HStack {
                    Image(systemName: "person.circle")
                    VStack(alignment: .leading) {
                        Text("Ada Lovelace")
                        Text("Administrator")
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("profile")
                Button {
                } label: {
                    Image(systemName: "heart")
                        .frame(width: 30, height: 30)
                }
                .accessibilityIdentifier("unlabeled")
                Button {
                } label: {
                    Image(systemName: "square.and.arrow.up")
                        .frame(width: 60, height: 60)
                }
                .accessibilityLabel("Share")
                .accessibilityHint("Shares the profile")
                .accessibilityIdentifier("share")
                Slider(value: $volume)
                    .accessibilityLabel("Volume")
                    .accessibilityValue("\(Int(volume * 100)) percent")
                    .accessibilityIdentifier("volume")
                Toggle("Notifications", isOn: $on)
                    .accessibilityIdentifier("toggle")
                Image(systemName: "sparkles")
                    .accessibilityHidden(true)
                    .accessibilityIdentifier("decoration")
                Text("Selected tab")
                    .accessibilityAddTraits([.isButton, .isSelected])
                    .accessibilityRemoveTraits(.isButton)
                    .accessibilityIdentifier("traits")
            }
            .padding()
            .navigationTitle("Profile")
        }
    }
}

#Preview {
    InspectorView()
}
