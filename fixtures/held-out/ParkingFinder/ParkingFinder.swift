import SwiftUI
import MapKit

// MARK: - Model

struct ParkingLot: Identifiable, Hashable {
    let id: String
    let name: String
    let address: String
    let latitude: Double
    let longitude: Double
    let hourlyRate: Decimal
    let totalSpaces: Int
    var freeSpaces: Int
    let hasEVCharging: Bool
    let isCovered: Bool
    let maxHeightMeters: Double
    let walkMinutes: Int

    var coordinate: CLLocationCoordinate2D { CLLocationCoordinate2D(latitude: latitude, longitude: longitude) }
    var occupancy: Double { 1 - Double(freeSpaces) / Double(max(totalSpaces, 1)) }
    var availabilityColor: Color { freeSpaces == 0 ? .red : occupancy > 0.85 ? .orange : .green }

    static let samples: [ParkingLot] = [
        ParkingLot(id: "p1", name: "Ferry Plaza Garage", address: "1 Embarcadero", latitude: 37.7952, longitude: -122.3937, hourlyRate: 6.5, totalSpaces: 420, freeSpaces: 38, hasEVCharging: true, isCovered: true, maxHeightMeters: 2.1, walkMinutes: 4),
        ParkingLot(id: "p2", name: "Mission St Lot", address: "560 Mission St", latitude: 37.7887, longitude: -122.3992, hourlyRate: 4.0, totalSpaces: 80, freeSpaces: 3, hasEVCharging: false, isCovered: false, maxHeightMeters: 4.0, walkMinutes: 9),
        ParkingLot(id: "p3", name: "Union Square Garage", address: "333 Post St", latitude: 37.7880, longitude: -122.4075, hourlyRate: 8.0, totalSpaces: 985, freeSpaces: 211, hasEVCharging: true, isCovered: true, maxHeightMeters: 2.0, walkMinutes: 14),
        ParkingLot(id: "p4", name: "Battery St Parking", address: "250 Battery St", latitude: 37.7940, longitude: -122.4003, hourlyRate: 5.25, totalSpaces: 150, freeSpaces: 0, hasEVCharging: false, isCovered: true, maxHeightMeters: 2.2, walkMinutes: 6),
        ParkingLot(id: "p5", name: "Howard & Spear", address: "201 Spear St", latitude: 37.7912, longitude: -122.3925, hourlyRate: 3.75, totalSpaces: 60, freeSpaces: 22, hasEVCharging: true, isCovered: false, maxHeightMeters: 4.0, walkMinutes: 7)
    ]
}

struct ParkingFilters: Equatable {
    var evOnly = false
    var coveredOnly = false
    var hideFull = true
    var maxRate: Double = 10
}

// MARK: - Screen

struct ParkingFinder: View {
    @State private var lots = ParkingLot.samples
    @State private var filters = ParkingFilters()
    @State private var selectedID: ParkingLot.ID?
    @State private var showFilters = false
    @State private var reservedID: ParkingLot.ID?
    @State private var position: MapCameraPosition = .region(MKCoordinateRegion(
        center: CLLocationCoordinate2D(latitude: 37.7915, longitude: -122.3990),
        span: MKCoordinateSpan(latitudeDelta: 0.022, longitudeDelta: 0.022)
    ))

    private var visibleLots: [ParkingLot] {
        lots.filter { lot in
            (!filters.evOnly || lot.hasEVCharging)
            && (!filters.coveredOnly || lot.isCovered)
            && (!filters.hideFull || lot.freeSpaces > 0)
            && NSDecimalNumber(decimal: lot.hourlyRate).doubleValue <= filters.maxRate
        }
    }

    private var selectedLot: ParkingLot? { lots.first { $0.id == selectedID } }

    var body: some View {
        Map(position: $position) {
            UserAnnotation()
            ForEach(visibleLots) { lot in
                Annotation(lot.name, coordinate: lot.coordinate, anchor: .bottom) {
                    LotPin(lot: lot, isSelected: lot.id == selectedID)
                        .onTapGesture {
                            withAnimation(.snappy) { selectedID = lot.id }
                        }
                }
                .annotationTitles(.hidden)
            }
        }
        .mapStyle(.standard(pointsOfInterest: .excludingAll))
        .mapControls {
            MapUserLocationButton()
            MapCompass()
            MapScaleView()
        }
        .safeAreaInset(edge: .top) {
            HStack {
                Label("\(visibleLots.count) garages nearby", systemImage: "parkingsign.circle.fill")
                    .font(.subheadline.weight(.semibold))
                Spacer()
                Button {
                    showFilters = true
                } label: {
                    Image(systemName: filters == ParkingFilters() ? "line.3.horizontal.decrease.circle" : "line.3.horizontal.decrease.circle.fill")
                        .font(.title2)
                }
                .accessibilityLabel("Filters")
            }
            .padding(.horizontal)
            .padding(.vertical, 10)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
            .padding(.horizontal)
        }
        .safeAreaInset(edge: .bottom) {
            if let lot = selectedLot {
                LotCard(lot: lot, isReserved: reservedID == lot.id) {
                    reservedID = lot.id
                    if let index = lots.firstIndex(where: { $0.id == lot.id }) {
                        lots[index].freeSpaces = max(0, lots[index].freeSpaces - 1)
                    }
                } onClose: {
                    withAnimation(.snappy) { selectedID = nil }
                }
                .padding()
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .sheet(isPresented: $showFilters) {
            FilterSheet(filters: $filters)
                .presentationDetents([.height(340)])
        }
        .onChange(of: visibleLots.map(\.id)) { _, ids in
            if let selectedID, !ids.contains(selectedID) { self.selectedID = nil }
        }
        .sensoryFeedback(.selection, trigger: selectedID)
        .sensoryFeedback(.success, trigger: reservedID)
    }
}

// MARK: - Subviews

struct LotPin: View {
    let lot: ParkingLot
    let isSelected: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 3) {
                Image(systemName: lot.hasEVCharging ? "bolt.car.fill" : "car.fill")
                Text(lot.freeSpaces == 0 ? "Full" : "\(lot.freeSpaces)")
                    .monospacedDigit()
            }
            .font(.caption.bold())
            .foregroundStyle(.white)
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(lot.availabilityColor, in: Capsule())
            .overlay(Capsule().strokeBorder(.white, lineWidth: isSelected ? 2.5 : 1))
            Image(systemName: "triangle.fill")
                .font(.system(size: 8))
                .rotationEffect(.degrees(180))
                .foregroundStyle(lot.availabilityColor)
                .offset(y: -2)
        }
        .scaleEffect(isSelected ? 1.25 : 1, anchor: .bottom)
        .shadow(radius: isSelected ? 6 : 2)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(lot.name), \(lot.freeSpaces) spaces free")
        .accessibilityAddTraits(.isButton)
    }
}

struct LotCard: View {
    let lot: ParkingLot
    let isReserved: Bool
    let onReserve: () -> Void
    let onClose: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(lot.name).font(.headline)
                    Text("\(lot.address) · \(lot.walkMinutes) min walk")
                        .font(.subheadline).foregroundStyle(.secondary)
                }
                Spacer()
                Button(action: onClose) {
                    Image(systemName: "xmark.circle.fill")
                        .font(.title2)
                        .symbolRenderingMode(.hierarchical)
                        .foregroundStyle(.secondary)
                }
                .accessibilityLabel("Close")
            }

            HStack(spacing: 16) {
                fact(lot.hourlyRate.formatted(.currency(code: "USD")), "per hour")
                fact("\(lot.freeSpaces)/\(lot.totalSpaces)", "free")
                fact(lot.maxHeightMeters.formatted(.number.precision(.fractionLength(1))) + " m", "max height")
            }

            ProgressView(value: lot.occupancy) {
                Text("\(Int(lot.occupancy * 100))% full").font(.caption)
            }
            .tint(lot.availabilityColor)

            HStack(spacing: 8) {
                if lot.hasEVCharging { tag("EV charging", "bolt.fill") }
                if lot.isCovered { tag("Covered", "house.fill") }
            }

            HStack {
                Button(action: onReserve) {
                    Label(isReserved ? "Reserved" : "Reserve a spot", systemImage: isReserved ? "checkmark" : "calendar.badge.plus")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .disabled(isReserved || lot.freeSpaces == 0)

                Link(destination: URL(string: "http://maps.apple.com/?daddr=\(lot.latitude),\(lot.longitude)")!) {
                    Label("Directions", systemImage: "arrow.triangle.turn.up.right.diamond.fill")
                }
                .buttonStyle(.bordered)
            }
            .controlSize(.large)
        }
        .padding()
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 22))
    }

    private func fact(_ value: String, _ caption: String) -> some View {
        VStack(alignment: .leading) {
            Text(value).font(.title3.bold().monospacedDigit())
            Text(caption).font(.caption).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }

    private func tag(_ title: String, _ symbol: String) -> some View {
        Label(title, systemImage: symbol)
            .font(.caption.weight(.medium))
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(Color(.tertiarySystemFill), in: Capsule())
    }
}

struct FilterSheet: View {
    @Binding var filters: ParkingFilters
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Toggle("EV charging", isOn: $filters.evOnly)
                Toggle("Covered only", isOn: $filters.coveredOnly)
                Toggle("Hide full garages", isOn: $filters.hideFull)
                VStack(alignment: .leading) {
                    Text("Max \(filters.maxRate.formatted(.currency(code: "USD"))) per hour")
                    Slider(value: $filters.maxRate, in: 2...10, step: 0.5)
                }
            }
            .navigationTitle("Filters")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Reset") { filters = ParkingFilters() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}

#Preview {
    ParkingFinder()
}
