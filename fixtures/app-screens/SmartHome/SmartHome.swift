import SwiftUI

enum DeviceKind: String, CaseIterable, Identifiable {
    case light, thermostat, speaker, lock, camera, blinds

    var id: Self { self }

    var symbol: String {
        switch self {
        case .light: "lightbulb.fill"
        case .thermostat: "thermometer.medium"
        case .speaker: "hifispeaker.fill"
        case .lock: "lock.fill"
        case .camera: "web.camera.fill"
        case .blinds: "blinds.horizontal.closed"
        }
    }

    var tint: Color {
        switch self {
        case .light: .yellow
        case .thermostat: .orange
        case .speaker: .purple
        case .lock: .green
        case .camera: .blue
        case .blinds: .teal
        }
    }
}

struct Device: Identifiable, Hashable {
    let id = UUID()
    var name: String
    var room: String
    var kind: DeviceKind
    var isOn: Bool
    var level: Double = 0.5

    var status: String {
        guard isOn else { return kind == .lock ? "Unlocked" : "Off" }
        return switch kind {
        case .light: "\(Int(level * 100))%"
        case .thermostat: Measurement(value: 18 + level * 8, unit: UnitTemperature.celsius)
            .formatted(.measurement(width: .narrow, numberFormatStyle: .number.precision(.fractionLength(1))))
        case .speaker: "Playing"
        case .lock: "Locked"
        case .camera: "Live"
        case .blinds: "Closed"
        }
    }
}

@Observable
final class HomeModel {
    var devices: [Device] = [
        Device(name: "Ceiling Lamp", room: "Living Room", kind: .light, isOn: true, level: 0.8),
        Device(name: "Nest", room: "Living Room", kind: .thermostat, isOn: true, level: 0.42),
        Device(name: "Front Door", room: "Hallway", kind: .lock, isOn: true),
        Device(name: "HomePod", room: "Kitchen", kind: .speaker, isOn: false),
        Device(name: "Garden Cam", room: "Outside", kind: .camera, isOn: true),
        Device(name: "Blinds", room: "Bedroom", kind: .blinds, isOn: false),
    ]
    var selectedRoom: String?

    var rooms: [String] {
        devices.map(\.room).reduce(into: [String]()) { result, room in
            if !result.contains(room) { result.append(room) }
        }
    }

    var visibleDevices: [Device] {
        guard let selectedRoom else { return devices }
        return devices.filter { $0.room == selectedRoom }
    }

    var activeCount: Int { devices.count(where: \.isOn) }
}

struct SmartHomeView: View {
    @State private var model = HomeModel()
    @State private var brightness = 0.8

    private let columns = [GridItem(.adaptive(minimum: 150), spacing: 14)]

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    climateCard
                    roomPicker
                    LazyVGrid(columns: columns, spacing: 14) {
                        ForEach($model.devices) { $device in
                            if model.selectedRoom == nil || device.room == model.selectedRoom {
                                DeviceTile(device: $device)
                            }
                        }
                    }
                }
                .padding(.horizontal)
            }
            .background {
                LinearGradient(
                    colors: [Color(red: 0.09, green: 0.11, blue: 0.22), Color(red: 0.23, green: 0.17, blue: 0.36)],
                    startPoint: .top,
                    endPoint: .bottom
                )
                .ignoresSafeArea()
            }
            .navigationTitle("My Home")
            .toolbarColorScheme(.dark, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Add", systemImage: "plus") {}
                        .buttonStyle(.bordered)
                        .buttonBorderShape(.circle)
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private var climateCard: some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 6) {
                Label("Living Room", systemImage: "sofa.fill")
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(.secondary)
                Text("21.4°")
                    .font(.system(size: 56, weight: .thin, design: .rounded))
                    .contentTransition(.numericText())
                Text("**\(model.activeCount)** devices are on")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Gauge(value: brightness) {
                Image(systemName: "sun.max.fill")
            } currentValueLabel: {
                Text(brightness, format: .percent.precision(.fractionLength(0)))
            }
            .gaugeStyle(.accessoryCircular)
            .tint(Gradient(colors: [.orange, .yellow]))
            .scaleEffect(1.2)
            .padding(8)
        }
        .padding(20)
        .background(.ultraThinMaterial, in: .rect(cornerRadius: 28))
        .overlay {
            RoundedRectangle(cornerRadius: 28)
                .strokeBorder(.white.opacity(0.15), lineWidth: 1)
        }
    }

    private var roomPicker: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                chip("All", isSelected: model.selectedRoom == nil) { model.selectedRoom = nil }
                ForEach(model.rooms, id: \.self) { room in
                    chip(room, isSelected: model.selectedRoom == room) { model.selectedRoom = room }
                }
            }
        }
        .scrollIndicators(.hidden)
        .scrollClipDisabled()
    }

    private func chip(_ title: LocalizedStringKey, isSelected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: { withAnimation(.snappy) { action() } }) {
            Text(title)
                .font(.subheadline.weight(.semibold))
                .padding(.horizontal, 16)
                .padding(.vertical, 9)
                .foregroundStyle(isSelected ? AnyShapeStyle(.black) : AnyShapeStyle(.primary))
                .background(isSelected ? AnyShapeStyle(.white) : AnyShapeStyle(.thinMaterial), in: .capsule)
        }
        .buttonStyle(.plain)
    }

    private func chip(_ title: String, isSelected: Bool, action: @escaping () -> Void) -> some View {
        chip(LocalizedStringKey(title), isSelected: isSelected, action: action)
    }
}

struct DeviceTile: View {
    @Binding var device: Device

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Image(systemName: device.kind.symbol)
                    .font(.title2)
                    .symbolRenderingMode(.hierarchical)
                    .foregroundStyle(device.isOn ? device.kind.tint : .secondary)
                    .symbolEffect(.bounce, value: device.isOn)
                Spacer()
                Toggle("Power", isOn: $device.isOn.animation(.spring))
                    .labelsHidden()
                    .tint(device.kind.tint)
                    .scaleEffect(0.8, anchor: .trailing)
            }
            Spacer(minLength: 0)
            VStack(alignment: .leading, spacing: 2) {
                Text(device.name)
                    .font(.headline)
                    .lineLimit(1)
                Text(device.status)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(16)
        .frame(height: 130)
        .background {
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .fill(device.isOn ? device.kind.tint.opacity(0.18).gradient : Color.white.opacity(0.06).gradient)
        }
        .contextMenu {
            Button("Rename", systemImage: "pencil") {}
            Button("Remove", systemImage: "trash", role: .destructive) {}
        }
    }
}

#Preview {
    SmartHomeView()
}
