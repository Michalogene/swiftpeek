import SwiftUI

enum OrderStage: Int, CaseIterable, Identifiable {
    case placed, packed, shipped, outForDelivery, delivered

    var id: Int { rawValue }

    var title: String {
        switch self {
        case .placed: "Order placed"
        case .packed: "Packed"
        case .shipped: "Shipped"
        case .outForDelivery: "Out for delivery"
        case .delivered: "Delivered"
        }
    }

    var symbol: String {
        switch self {
        case .placed: "cart.fill"
        case .packed: "shippingbox.fill"
        case .shipped: "airplane"
        case .outForDelivery: "truck.box.fill"
        case .delivered: "checkmark.seal.fill"
        }
    }
}

struct OrderTrackingView: View {
    @State private var current: OrderStage = .shipped

    private var progress: Double {
        Double(current.rawValue) / Double(OrderStage.allCases.count - 1)
    }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Order #A-20481")
                        .font(.headline)
                    Text("Arriving Thursday")
                        .font(.largeTitle.bold())
                    ProgressView(value: progress)
                        .tint(.indigo)
                }

                VStack(alignment: .leading, spacing: 0) {
                    ForEach(OrderStage.allCases) { stage in
                        let reached = stage.rawValue <= current.rawValue
                        HStack(alignment: .top, spacing: 14) {
                            VStack(spacing: 0) {
                                Image(systemName: stage.symbol)
                                    .font(.footnote)
                                    .foregroundStyle(reached ? .white : .secondary)
                                    .frame(width: 32, height: 32)
                                    .background(Circle().fill(reached ? Color.indigo : Color(.systemGray5)))
                                if stage != .delivered {
                                    Rectangle()
                                        .fill(stage.rawValue < current.rawValue ? Color.indigo : Color(.systemGray5))
                                        .frame(width: 3, height: 28)
                                }
                            }
                            VStack(alignment: .leading, spacing: 2) {
                                Text(stage.title)
                                    .fontWeight(stage == current ? .bold : .regular)
                                    .foregroundStyle(reached ? .primary : .secondary)
                                if stage == current {
                                    Text("Updated 2 h ago")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                            .padding(.top, 6)
                        }
                    }
                }

                Spacer()

                HStack {
                    Button("Previous") {
                        if let previous = OrderStage(rawValue: current.rawValue - 1) {
                            current = previous
                        }
                    }
                    .disabled(current == .placed)
                    Spacer()
                    Button("Advance") {
                        if let next = OrderStage(rawValue: current.rawValue + 1) {
                            current = next
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(.indigo)
                    .disabled(current == .delivered)
                }
            }
            .padding()
            .navigationTitle("Tracking")
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}

#Preview {
    OrderTrackingView()
}
