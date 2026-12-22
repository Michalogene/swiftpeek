import SwiftUI

// MARK: - Model

enum SeatTier: String, CaseIterable, Identifiable {
    case premium = "Premium", standard = "Standard", balcony = "Restricted view"
    var id: Self { self }

    var price: Decimal {
        switch self {
        case .premium: 89
        case .standard: 59
        case .balcony: 32
        }
    }

    var color: Color {
        switch self {
        case .premium: .purple
        case .standard: .teal
        case .balcony: .orange
        }
    }
}

struct Seat: Identifiable, Hashable {
    let row: String
    let number: Int
    let tier: SeatTier
    let isTaken: Bool
    let isWheelchair: Bool
    var id: String { "\(row)\(number)" }
}

struct SeatMap {
    static let rows = ["A", "B", "C", "D", "E", "F", "G", "H", "J", "K"]
    static let seatsPerRow = 14
    static let aisleAfter: Set<Int> = [3, 11]

    static func build() -> [[Seat]] {
        var generator = SeededGenerator(seed: 42)
        return rows.enumerated().map { rowIndex, row in
            (1...seatsPerRow).map { number in
                let tier: SeatTier = rowIndex < 3 ? .premium : rowIndex < 8 ? .standard : .balcony
                let middle = (4...11).contains(number)
                let takenChance = middle ? 0.55 : 0.3
                return Seat(row: row, number: number, tier: tier,
                            isTaken: Double.random(in: 0..<1, using: &generator) < takenChance,
                            isWheelchair: row == "H" && (number == 1 || number == seatsPerRow))
            }
        }
    }
}

/// Deterministic generator so the sample house looks the same on every launch.
struct SeededGenerator: RandomNumberGenerator {
    private var state: UInt64
    init(seed: UInt64) { state = seed }
    mutating func next() -> UInt64 {
        state &+= 0x9E3779B97F4A7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58476D1CE4E5B9
        z = (z ^ (z >> 27)) &* 0x94D049BB133111EB
        return z ^ (z >> 31)
    }
}

// MARK: - Screen

struct SeatPicker: View {
    private let seatRows = SeatMap.build()
    private let maxSeats = 6
    @State private var selected: [Seat] = []
    @State private var limitWarning = false
    @State private var zoom: CGFloat = 1
    @State private var confirmed = false

    private var total: Decimal { selected.reduce(Decimal.zero) { $0 + $1.tier.price } }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                showHeader
                ScrollView([.horizontal, .vertical]) {
                    VStack(spacing: 18) {
                        stage
                        VStack(spacing: 6) {
                            ForEach(seatRows, id: \.first?.row) { row in
                                seatRow(row)
                            }
                        }
                    }
                    .padding(24)
                    .scaleEffect(zoom)
                    .frame(width: 600 * zoom, height: 480 * zoom)
                }
                .scrollIndicators(.hidden)
                .overlay(alignment: .bottomTrailing) { zoomControls }
                legend
                summaryBar
            }
            .navigationTitle("Choose Seats")
            .navigationBarTitleDisplayMode(.inline)
            .sensoryFeedback(.selection, trigger: selected.count)
            .sensoryFeedback(.warning, trigger: limitWarning) { _, new in new }
            .alert("Up to \(maxSeats) seats per order", isPresented: $limitWarning) {
                Button("OK", role: .cancel) {}
            }
            .alert("Seats held for 10 minutes", isPresented: $confirmed) {
                Button("Continue to payment") {}
            } message: {
                Text(selected.map(\.id).formatted(.list(type: .and)) + " · " + total.formatted(.currency(code: "USD")))
            }
        }
    }

    private var showHeader: some View {
        HStack(spacing: 12) {
            RoundedRectangle(cornerRadius: 8)
                .fill(LinearGradient(colors: [.purple, .indigo], startPoint: .top, endPoint: .bottom))
                .frame(width: 44, height: 56)
                .overlay(Image(systemName: "theatermasks.fill").foregroundStyle(.white))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text("The Lantern Keeper").font(.headline)
                Text("Orpheum Theatre · Fri, Jan 16 · 7:30 PM")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
        .padding()
    }

    private var stage: some View {
        Text("STAGE")
            .font(.caption.weight(.heavy))
            .tracking(6)
            .foregroundStyle(.secondary)
            .frame(width: 380, height: 30)
            .background(
                UnevenRoundedRectangle(cornerRadii: RectangleCornerRadii(bottomLeading: 60, bottomTrailing: 60))
                    .fill(Color(.tertiarySystemFill))
            )
            .accessibilityAddTraits(.isHeader)
    }

    private func seatRow(_ row: [Seat]) -> some View {
        HStack(spacing: 4) {
            Text(row.first?.row ?? "")
                .font(.caption2.bold())
                .foregroundStyle(.secondary)
                .frame(width: 16)
            ForEach(row) { seat in
                SeatView(seat: seat, isSelected: selected.contains(seat))
                    .onTapGesture { toggle(seat) }
                if SeatMap.aisleAfter.contains(seat.number) {
                    Color.clear.frame(width: 18, height: 1)
                }
            }
            Text(row.first?.row ?? "")
                .font(.caption2.bold())
                .foregroundStyle(.secondary)
                .frame(width: 16)
        }
    }

    private var zoomControls: some View {
        VStack(spacing: 0) {
            Button { withAnimation(.snappy) { zoom = min(zoom + 0.25, 1.75) } } label: {
                Image(systemName: "plus").frame(width: 40, height: 40)
            }
            .accessibilityLabel("Zoom in")
            Divider().frame(width: 40)
            Button { withAnimation(.snappy) { zoom = max(zoom - 0.25, 0.75) } } label: {
                Image(systemName: "minus").frame(width: 40, height: 40)
            }
            .accessibilityLabel("Zoom out")
        }
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10))
        .padding()
    }

    private var legend: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 16) {
                ForEach(SeatTier.allCases) { tier in
                    HStack(spacing: 6) {
                        RoundedRectangle(cornerRadius: 3).fill(tier.color).frame(width: 14, height: 14)
                        Text("\(tier.rawValue) \(tier.price.formatted(.currency(code: "USD").precision(.fractionLength(0))))")
                    }
                }
                HStack(spacing: 6) {
                    RoundedRectangle(cornerRadius: 3).fill(Color(.systemGray4)).frame(width: 14, height: 14)
                    Text("Taken")
                }
            }
            .font(.caption)
            .padding(.horizontal)
            .padding(.vertical, 10)
        }
        .scrollIndicators(.hidden)
    }

    private var summaryBar: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(selected.isEmpty ? "No seats selected" : selected.map(\.id).joined(separator: ", "))
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                Text(total, format: .currency(code: "USD"))
                    .font(.title3.bold().monospacedDigit())
                    .contentTransition(.numericText())
            }
            Spacer()
            Button("Continue") { confirmed = true }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .disabled(selected.isEmpty)
        }
        .padding()
        .background(.bar)
        .animation(.snappy, value: selected)
    }

    private func toggle(_ seat: Seat) {
        guard !seat.isTaken else { return }
        if let index = selected.firstIndex(of: seat) {
            selected.remove(at: index)
        } else if selected.count >= maxSeats {
            limitWarning = true
        } else {
            selected.append(seat)
        }
    }
}

struct SeatView: View {
    let seat: Seat
    let isSelected: Bool

    var body: some View {
        UnevenRoundedRectangle(cornerRadii: RectangleCornerRadii(topLeading: 8, bottomLeading: 3, bottomTrailing: 3, topTrailing: 8))
            .fill(fill)
            .frame(width: 28, height: 28)
            .overlay {
                if isSelected {
                    Image(systemName: "checkmark").font(.caption.bold()).foregroundStyle(.white)
                } else if seat.isWheelchair {
                    Image(systemName: "figure.roll").font(.caption2).foregroundStyle(.white)
                }
            }
            .overlay(
                UnevenRoundedRectangle(cornerRadii: RectangleCornerRadii(topLeading: 8, bottomLeading: 3, bottomTrailing: 3, topTrailing: 8))
                    .strokeBorder(isSelected ? Color.primary : .clear, lineWidth: 2)
            )
            .scaleEffect(isSelected ? 1.1 : 1)
            .animation(.spring(duration: 0.25), value: isSelected)
            .contentShape(Rectangle())
            .accessibilityElement()
            .accessibilityLabel("Row \(seat.row), seat \(seat.number), \(seat.tier.rawValue)\(seat.isWheelchair ? ", wheelchair space" : "")")
            .accessibilityValue(seat.isTaken ? "Unavailable" : isSelected ? "Selected" : seat.tier.price.formatted(.currency(code: "USD")))
            .accessibilityAddTraits(seat.isTaken ? [] : .isButton)
            .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    private var fill: Color {
        if seat.isTaken { return Color(.systemGray4) }
        return isSelected ? seat.tier.color : seat.tier.color.opacity(0.55)
    }
}

#Preview {
    SeatPicker()
}
