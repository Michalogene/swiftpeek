import SwiftUI

struct CartLine: Identifiable {
    let id: Int
    let name: String
    let unitPrice: Double
    var quantity: Int
}

enum ShippingOption: String, CaseIterable, Identifiable {
    case standard
    case express

    var id: String { rawValue }

    var title: String {
        switch self {
        case .standard: "Standard (3–5 days)"
        case .express: "Express (next day)"
        }
    }

    var cost: Double {
        switch self {
        case .standard: 0
        case .express: 9.99
        }
    }
}

struct CartView: View {
    @State private var lines = [
        CartLine(id: 1, name: "Ceramic Mug", unitPrice: 14.0, quantity: 2),
        CartLine(id: 2, name: "Pour-Over Kettle", unitPrice: 59.0, quantity: 1),
        CartLine(id: 3, name: "Coffee Beans 250 g", unitPrice: 12.5, quantity: 3),
    ]
    @State private var shipping: ShippingOption = .standard
    @State private var promoCode = ""

    private var subtotal: Double {
        lines.reduce(0) { $0 + $1.unitPrice * Double($1.quantity) }
    }

    private var discount: Double {
        promoCode.uppercased() == "WELCOME10" ? subtotal * 0.1 : 0
    }

    private var total: Double {
        subtotal - discount + shipping.cost
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach($lines) { $line in
                        HStack {
                            VStack(alignment: .leading) {
                                Text(line.name)
                                Text(line.unitPrice, format: .currency(code: "EUR"))
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Stepper("\(line.quantity)", value: $line.quantity, in: 0...9)
                                .fixedSize()
                        }
                    }
                }

                Section("Shipping") {
                    Picker("Shipping", selection: $shipping) {
                        ForEach(ShippingOption.allCases) { option in
                            Text(option.title).tag(option)
                        }
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                }

                Section {
                    TextField("Promo code", text: $promoCode)
                        .textInputAutocapitalization(.characters)
                }

                Section {
                    row("Subtotal", subtotal)
                    if discount > 0 {
                        row("Discount", -discount)
                            .foregroundStyle(.green)
                    }
                    row("Shipping", shipping.cost)
                    row("Total", total)
                        .font(.headline)
                }

                Button("Checkout") {}
                    .frame(maxWidth: .infinity)
                    .disabled(total == 0)
            }
            .navigationTitle("Cart")
        }
    }

    private func row(_ label: String, _ amount: Double) -> some View {
        LabeledContent(label) {
            Text(amount, format: .currency(code: "EUR"))
        }
    }
}

#Preview {
    CartView()
}
