import SwiftUI
import CoreImage.CIFilterBuiltins

// MARK: - Model

struct BoardingPassInfo {
    let passenger: String
    let airline: String
    let flightNumber: String
    let fromCode: String
    let fromCity: String
    let toCode: String
    let toCity: String
    let departure: Date
    let arrival: Date
    let gate: String
    let terminal: String
    let seat: String
    let group: String
    let cabin: String
    let confirmation: String
    let aircraft: String

    var boardingTime: Date { departure.addingTimeInterval(-40 * 60) }
    var duration: Duration { .seconds(arrival.timeIntervalSince(departure)) }
    var barcodePayload: String { "M1\(passenger.uppercased())/\(confirmation) \(fromCode)\(toCode) \(flightNumber) \(seat)" }

    static let sample: BoardingPassInfo = {
        let departure = Date.now.addingTimeInterval(2 * 3600 + 15 * 60)
        return BoardingPassInfo(
            passenger: "Amara Okafor", airline: "Northwind Air", flightNumber: "NW 482",
            fromCode: "SFO", fromCity: "San Francisco", toCode: "JFK", toCity: "New York",
            departure: departure, arrival: departure.addingTimeInterval(5 * 3600 + 25 * 60),
            gate: "B14", terminal: "2", seat: "17A", group: "3", cabin: "Main Cabin",
            confirmation: "QX7P2L", aircraft: "Airbus A321neo"
        )
    }()
}

// MARK: - Barcode

enum Barcode {
    static func qr(_ string: String) -> Image {
        let context = CIContext()
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(string.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage?.transformed(by: CGAffineTransform(scaleX: 10, y: 10)),
              let cgImage = context.createCGImage(output, from: output.extent) else {
            return Image(systemName: "qrcode")
        }
        return Image(decorative: cgImage, scale: 1)
    }
}

// MARK: - Shapes

struct NotchedRect: Shape {
    enum NotchedEdge { case top, bottom }
    var edge: NotchedEdge
    var cornerRadius: CGFloat = 22
    var notchRadius: CGFloat = 14

    func path(in rect: CGRect) -> Path {
        let radii = edge == .bottom
            ? RectangleCornerRadii(topLeading: cornerRadius, bottomLeading: 0, bottomTrailing: 0, topTrailing: cornerRadius)
            : RectangleCornerRadii(topLeading: 0, bottomLeading: cornerRadius, bottomTrailing: cornerRadius, topTrailing: 0)
        let base = UnevenRoundedRectangle(cornerRadii: radii).path(in: rect)
        let y = edge == .bottom ? rect.maxY : rect.minY
        var notches = Path()
        notches.addEllipse(in: CGRect(x: rect.minX - notchRadius, y: y - notchRadius, width: notchRadius * 2, height: notchRadius * 2))
        notches.addEllipse(in: CGRect(x: rect.maxX - notchRadius, y: y - notchRadius, width: notchRadius * 2, height: notchRadius * 2))
        return base.subtracting(notches)
    }
}

struct DashedLine: Shape {
    func path(in rect: CGRect) -> Path {
        Path { p in
            p.move(to: CGPoint(x: rect.minX, y: rect.midY))
            p.addLine(to: CGPoint(x: rect.maxX, y: rect.midY))
        }
    }
}

// MARK: - Screen

struct BoardingPass: View {
    private let info = BoardingPassInfo.sample
    @State private var showDetails = false
    @State private var gateAlerts = true
    @State private var addedToWallet = false

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 20) {
                    VStack(spacing: 0) {
                        topHalf
                        bottomHalf
                    }
                    .shadow(color: .black.opacity(0.12), radius: 16, y: 8)

                    statusCard
                    actionButtons
                }
                .padding()
            }
            .background(Color(.systemGroupedBackground))
            .navigationTitle("Boarding Pass")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ShareLink(item: "\(info.flightNumber) \(info.fromCode) → \(info.toCode), seat \(info.seat). Confirmation \(info.confirmation)")
            }
            .sheet(isPresented: $showDetails) {
                FlightDetailsSheet(info: info)
                    .presentationDetents([.medium, .large])
            }
            .sensoryFeedback(.success, trigger: addedToWallet)
        }
    }

    private var topHalf: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack {
                Label(info.airline, systemImage: "airplane.circle.fill")
                    .font(.headline)
                Spacer()
                Text(info.flightNumber)
                    .font(.subheadline.monospaced().weight(.semibold))
            }
            .foregroundStyle(.white)

            HStack(alignment: .center) {
                airport(code: info.fromCode, city: info.fromCity, time: info.departure, alignment: .leading)
                Spacer()
                VStack(spacing: 4) {
                    Image(systemName: "airplane")
                        .font(.title2)
                    Text(info.duration.formatted(.units(allowed: [.hours, .minutes], width: .narrow)))
                        .font(.caption2.weight(.medium))
                }
                .foregroundStyle(.white.opacity(0.85))
                Spacer()
                airport(code: info.toCode, city: info.toCity, time: info.arrival, alignment: .trailing)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("From \(info.fromCity) \(info.fromCode) to \(info.toCity) \(info.toCode), departs \(info.departure.formatted(date: .omitted, time: .shortened))")

            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 12) {
                GridRow {
                    field("Passenger", info.passenger)
                        .gridCellColumns(2)
                    field("Cabin", info.cabin)
                        .gridCellColumns(2)
                }
                GridRow {
                    field("Boarding", info.boardingTime.formatted(date: .omitted, time: .shortened))
                    field("Gate", info.gate)
                    field("Seat", info.seat)
                    field("Group", info.group)
                }
            }
        }
        .padding(20)
        .padding(.bottom, 8)
        .background(
            LinearGradient(colors: [.indigo, .blue], startPoint: .topLeading, endPoint: .bottomTrailing),
            in: NotchedRect(edge: .bottom)
        )
    }

    private var bottomHalf: some View {
        VStack(spacing: 12) {
            Barcode.qr(info.barcodePayload)
                .interpolation(.none)
                .resizable()
                .scaledToFit()
                .frame(width: 170, height: 170)
                .padding(10)
                .background(.white, in: RoundedRectangle(cornerRadius: 12))
                .accessibilityLabel("Boarding barcode for \(info.passenger)")
            Text("Confirmation \(info.confirmation)")
                .font(.footnote.monospaced())
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 24)
        .background(Color(.secondarySystemGroupedBackground), in: NotchedRect(edge: .top))
        .overlay(alignment: .top) {
            DashedLine()
                .stroke(Color.secondary.opacity(0.5), style: StrokeStyle(lineWidth: 1, dash: [6, 5]))
                .frame(height: 1)
                .padding(.horizontal, 20)
        }
    }

    private var statusCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label("On time", systemImage: "checkmark.circle.fill")
                    .foregroundStyle(.green)
                    .font(.subheadline.weight(.semibold))
                Spacer()
                Text("Terminal \(info.terminal)")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            HStack(spacing: 4) {
                Text("Boarding starts in")
                Text(info.boardingTime, style: .relative)
                    .monospacedDigit()
                    .fontWeight(.semibold)
            }
            .font(.subheadline)
            Toggle("Gate change alerts", isOn: $gateAlerts)
                .font(.subheadline)
        }
        .padding()
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16))
    }

    private var actionButtons: some View {
        VStack(spacing: 12) {
            Button {
                addedToWallet = true
            } label: {
                Label(addedToWallet ? "Added to Wallet" : "Add to Apple Wallet",
                      systemImage: addedToWallet ? "checkmark" : "wallet.pass.fill")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .tint(.primary)
            .foregroundStyle(Color(.systemBackground))
            .controlSize(.large)
            .disabled(addedToWallet)

            Button("Flight Details") { showDetails = true }
                .buttonStyle(.bordered)
                .controlSize(.large)
                .frame(maxWidth: .infinity)
        }
    }

    private func airport(code: String, city: String, time: Date, alignment: HorizontalAlignment) -> some View {
        VStack(alignment: alignment, spacing: 2) {
            Text(code)
                .font(.system(size: 40, weight: .bold, design: .rounded))
            Text(city)
                .font(.caption)
                .opacity(0.85)
            Text(time, format: .dateTime.hour().minute())
                .font(.subheadline.weight(.semibold))
        }
        .foregroundStyle(.white)
    }

    private func field(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title.uppercased())
                .font(.caption2.weight(.semibold))
                .opacity(0.7)
            Text(value)
                .font(.subheadline.weight(.semibold))
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
        .foregroundStyle(.white)
        .accessibilityElement(children: .combine)
    }
}

// MARK: - Details sheet

struct FlightDetailsSheet: View {
    let info: BoardingPassInfo
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                Section("Flight") {
                    LabeledContent("Flight", value: info.flightNumber)
                    LabeledContent("Aircraft", value: info.aircraft)
                    LabeledContent("Duration", value: info.duration.formatted(.units(allowed: [.hours, .minutes], width: .wide)))
                }
                Section("Schedule") {
                    LabeledContent("Boarding", value: info.boardingTime.formatted(date: .abbreviated, time: .shortened))
                    LabeledContent("Departure", value: info.departure.formatted(date: .abbreviated, time: .shortened))
                    LabeledContent("Arrival", value: info.arrival.formatted(date: .abbreviated, time: .shortened))
                }
                Section("Baggage") {
                    LabeledContent("Carry-on", value: "1 bag + 1 personal item")
                    LabeledContent("Checked", value: "Not included")
                }
            }
            .navigationTitle("Details")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}

#Preview {
    BoardingPass()
}
