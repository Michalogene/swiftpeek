import SwiftUI

protocol Describable {
    var summary: String { get }
}

extension Describable {
    var summary: String { "No description" }
}

enum Shipment: Describable, Equatable {
    case pending
    case shipped(carrier: String, tracking: String)
    case delivered(daysAgo: Int)
    case returned(reason: String?)

    var summary: String {
        switch self {
        case .pending:
            return "Waiting to ship"
        case let .shipped(carrier, tracking) where tracking.count > 6:
            return "Shipped with \(carrier) (\(tracking.prefix(6))…)"
        case .shipped(let carrier, _):
            return "Shipped with \(carrier)"
        case .delivered(let days) where days == 0:
            return "Delivered today"
        case .delivered(let days):
            return "Delivered \(days) day\(days == 1 ? "" : "s") ago"
        case .returned(let reason?):
            return "Returned: \(reason)"
        case .returned(nil):
            return "Returned"
        }
    }

    var symbol: String {
        switch self {
        case .pending: "clock"
        case .shipped: "shippingbox"
        case .delivered: "checkmark.seal"
        case .returned: "arrow.uturn.backward"
        }
    }
}

struct Order: Identifiable {
    let id: Int
    var items: [String: Int]
    var shipment: Shipment
    var note: String? = nil

    var itemCount: Int { items.values.reduce(0, +) }
}

struct Plain: Describable {}

struct LanguageFeaturesView: View {
    @State private var orders: [Order] = [
        Order(id: 101, items: ["Socks": 2, "Hat": 1], shipment: .pending),
        Order(id: 102, items: ["Jacket": 1], shipment: .shipped(carrier: "UPS", tracking: "1Z999AA10123456784"), note: "Leave at door"),
        Order(id: 103, items: ["Gloves": 2], shipment: .delivered(daysAgo: 0)),
        Order(id: 104, items: ["Scarf": 1, "Boots": 1, "Socks": 3], shipment: .delivered(daysAgo: 3)),
        Order(id: 105, items: [:], shipment: .returned(reason: "Wrong size")),
        Order(id: 106, items: ["Belt": 1], shipment: .returned(reason: nil)),
    ]
    @State private var showDeliveredOnly = false

    private var visibleOrders: [Order] {
        orders
            .filter { order in
                guard showDeliveredOnly else { return true }
                if case .delivered = order.shipment { return true }
                return false
            }
            .sorted { $0.id > $1.id }
    }

    var body: some View {
        NavigationStack {
            List {
                Toggle("Delivered only", isOn: $showDeliveredOnly.animation())
                ForEach(visibleOrders) { order in
                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Label("#\(order.id)", systemImage: order.shipment.symbol)
                                .font(.headline)
                            Spacer()
                            Text("\(order.itemCount) item\(order.itemCount == 1 ? "" : "s")")
                                .foregroundStyle(.secondary)
                        }
                        Text(order.shipment.summary)
                            .font(.subheadline)
                        if let note = order.note, !note.isEmpty {
                            Text("“\(note)”")
                                .font(.caption)
                                .italic()
                        }
                        Text(order.items.keys.sorted().joined(separator: ", "))
                            .font(.caption)
                            .foregroundStyle(.tertiary)
                    }
                }
                Section {
                    Text(Plain().summary)
                }
            }
            .navigationTitle("Orders (\(visibleOrders.count))")
        }
    }
}

#Preview("All orders", traits: .sizeThatFitsLayout) {
    LanguageFeaturesView()
}
