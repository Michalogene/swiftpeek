import SwiftUI

// MARK: - Model

struct LineItem: Identifiable, Hashable {
    let id = UUID()
    var description: String
    var quantity: Int
    var rate: Decimal

    var amount: Decimal { Decimal(quantity) * rate }
}

enum InvoiceStatus: String, CaseIterable, Identifiable {
    case draft = "Draft", sent = "Sent", paid = "Paid", overdue = "Overdue"
    var id: Self { self }

    var color: Color {
        switch self {
        case .draft: .gray
        case .sent: .blue
        case .paid: .green
        case .overdue: .red
        }
    }
}

struct Invoice {
    var number: String
    var client: String
    var clientEmail: String
    var issued: Date
    var due: Date
    var status: InvoiceStatus
    var items: [LineItem]
    var taxPercent: Int
    var discount: Decimal
    var notes: String

    var subtotal: Decimal { items.reduce(Decimal.zero) { $0 + $1.amount } }
    var tax: Decimal { (subtotal - discount) * Decimal(taxPercent) / 100 }
    var total: Decimal { max(0, subtotal - discount + tax) }

    var isValid: Bool {
        !client.trimmingCharacters(in: .whitespaces).isEmpty
        && clientEmail.contains("@")
        && !items.isEmpty
        && items.allSatisfy { !$0.description.isEmpty && $0.quantity > 0 }
        && due >= issued
    }

    static let sample = Invoice(
        number: "INV-2041",
        client: "Harbor & Pine Architects",
        clientEmail: "accounts@harborpine.example",
        issued: .now,
        due: Calendar.current.date(byAdding: .day, value: 30, to: .now) ?? .now,
        status: .draft,
        items: [
            LineItem(description: "Brand identity workshop", quantity: 1, rate: 1800),
            LineItem(description: "Website design (hours)", quantity: 32, rate: 95),
            LineItem(description: "Stock photography license", quantity: 3, rate: 45)
        ],
        taxPercent: 8,
        discount: 150,
        notes: "Thank you for your business. Payment by bank transfer within 30 days."
    )
}

// MARK: - Screen

struct InvoiceEditor: View {
    @State private var invoice = Invoice.sample
    @State private var saved = Invoice.sample
    @State private var showDiscardConfirm = false
    @State private var showSentBanner = false
    @FocusState private var focusedItem: LineItem.ID?

    private let currency = Decimal.FormatStyle.Currency(code: "USD")
    private var hasChanges: Bool { invoice.items != saved.items || invoice.client != saved.client || invoice.discount != saved.discount || invoice.taxPercent != saved.taxPercent || invoice.status != saved.status || invoice.notes != saved.notes || invoice.due != saved.due || invoice.clientEmail != saved.clientEmail }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    HStack {
                        Text(invoice.number).font(.headline.monospaced())
                        Spacer()
                        Picker("Status", selection: $invoice.status) {
                            ForEach(InvoiceStatus.allCases) { status in
                                Text(status.rawValue).tag(status)
                            }
                        }
                        .labelsHidden()
                        .tint(invoice.status.color)
                    }
                }

                Section("Bill to") {
                    TextField("Client name", text: $invoice.client)
                        .textContentType(.organizationName)
                    TextField("Billing email", text: $invoice.clientEmail)
                        .keyboardType(.emailAddress)
                        .textContentType(.emailAddress)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }

                Section("Dates") {
                    DatePicker("Issued", selection: $invoice.issued, displayedComponents: .date)
                    DatePicker("Due", selection: $invoice.due, in: invoice.issued..., displayedComponents: .date)
                    HStack {
                        ForEach([15, 30, 60], id: \.self) { days in
                            Button("Net \(days)") {
                                invoice.due = Calendar.current.date(byAdding: .day, value: days, to: invoice.issued) ?? invoice.due
                            }
                            .buttonStyle(.bordered)
                            .font(.caption)
                        }
                    }
                }

                Section {
                    ForEach($invoice.items) { $item in
                        LineItemEditor(item: $item, currency: currency)
                            .focused($focusedItem, equals: item.id)
                    }
                    .onDelete { invoice.items.remove(atOffsets: $0) }
                    .onMove { invoice.items.move(fromOffsets: $0, toOffset: $1) }

                    Button {
                        let item = LineItem(description: "", quantity: 1, rate: 0)
                        withAnimation { invoice.items.append(item) }
                        focusedItem = item.id
                    } label: {
                        Label("Add line item", systemImage: "plus.circle.fill")
                    }
                } header: {
                    Text("Line items")
                } footer: {
                    if invoice.items.isEmpty { Text("Add at least one item to send this invoice.") }
                }

                Section("Adjustments") {
                    Stepper("Tax \(invoice.taxPercent)%", value: $invoice.taxPercent, in: 0...30)
                    LabeledContent("Discount") {
                        TextField("Discount", value: $invoice.discount, format: currency)
                            .keyboardType(.decimalPad)
                            .multilineTextAlignment(.trailing)
                    }
                }

                Section("Summary") {
                    summaryRow("Subtotal", invoice.subtotal)
                    summaryRow("Discount", -invoice.discount)
                    summaryRow("Tax (\(invoice.taxPercent)%)", invoice.tax)
                    LabeledContent {
                        Text(invoice.total, format: currency)
                            .font(.title3.bold().monospacedDigit())
                            .contentTransition(.numericText())
                            .animation(.snappy, value: invoice.total)
                    } label: {
                        Text("Total due").font(.headline)
                    }
                }

                Section("Notes") {
                    TextField("Notes to client", text: $invoice.notes, axis: .vertical)
                        .lineLimit(2...5)
                }
            }
            .navigationTitle("Edit Invoice")
            .navigationBarTitleDisplayMode(.inline)
            .navigationBarBackButtonHidden(hasChanges)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Revert") { showDiscardConfirm = true }
                        .disabled(!hasChanges)
                }
                ToolbarItem(placement: .primaryAction) { EditButton() }
                ToolbarItemGroup(placement: .bottomBar) {
                    Button("Save Draft") { saved = invoice }
                        .disabled(!hasChanges)
                    Spacer()
                    Button {
                        invoice.status = .sent
                        saved = invoice
                        showSentBanner = true
                    } label: {
                        Label("Send \(invoice.total.formatted(currency))", systemImage: "paperplane.fill")
                            .labelStyle(.titleAndIcon)
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(!invoice.isValid)
                }
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("Done") { focusedItem = nil; hideKeyboard() }
                }
            }
            .confirmationDialog("Discard your changes?", isPresented: $showDiscardConfirm, titleVisibility: .visible) {
                Button("Discard Changes", role: .destructive) { invoice = saved }
            }
            .alert("Invoice sent", isPresented: $showSentBanner) {
                Button("OK") {}
            } message: {
                Text("\(invoice.number) was emailed to \(invoice.clientEmail).")
            }
        }
    }

    private func summaryRow(_ title: String, _ value: Decimal) -> some View {
        LabeledContent(title) {
            Text(value, format: currency).monospacedDigit()
        }
    }

    private func hideKeyboard() {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
    }
}

struct LineItemEditor: View {
    @Binding var item: LineItem
    let currency: Decimal.FormatStyle.Currency

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            TextField("Description", text: $item.description)
                .font(.body.weight(.medium))
            HStack(spacing: 12) {
                Stepper(value: $item.quantity, in: 1...999) {
                    Text("× \(item.quantity)").monospacedDigit()
                }
                .fixedSize()
                TextField("Rate", value: $item.rate, format: currency)
                    .keyboardType(.decimalPad)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 110)
                Spacer()
                Text(item.amount, format: currency)
                    .font(.subheadline.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
    }
}

#Preview {
    InvoiceEditor()
}
