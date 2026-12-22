import SwiftUI

// MARK: - Model

enum IntakeStep: Int, CaseIterable, Identifiable {
    case about, symptoms, insurance, review
    var id: Int { rawValue }

    var title: String {
        switch self {
        case .about: "About you"
        case .symptoms: "Symptoms"
        case .insurance: "Insurance"
        case .review: "Review"
        }
    }
}

enum Symptom: String, CaseIterable, Identifiable {
    case fever = "Fever", cough = "Cough", soreThroat = "Sore throat", headache = "Headache"
    case fatigue = "Fatigue", nausea = "Nausea", shortnessOfBreath = "Shortness of breath", rash = "Rash"
    var id: String { rawValue }

    var symbol: String {
        switch self {
        case .fever: "thermometer.medium"
        case .cough: "lungs"
        case .soreThroat: "mouth"
        case .headache: "brain.head.profile"
        case .fatigue: "bed.double"
        case .nausea: "stomach"
        case .shortnessOfBreath: "wind"
        case .rash: "hand.raised"
        }
    }
}

@MainActor
@Observable
final class IntakeModel {
    var step: IntakeStep = .about
    var fullName = ""
    var birthDate = Calendar.current.date(byAdding: .year, value: -30, to: .now) ?? .now
    var phone = ""
    var symptoms: Set<Symptom> = []
    var severity: Double = 4
    var daysSinceOnset = 1
    var notes = ""
    var hasInsurance = true
    var insurer = ""
    var memberID = ""
    var consent = false
    var isSubmitting = false
    var submittedReference: String?

    var canAdvance: Bool {
        switch step {
        case .about:
            fullName.trimmingCharacters(in: .whitespaces).count >= 2 && phone.filter(\.isNumber).count >= 10
        case .symptoms:
            !symptoms.isEmpty
        case .insurance:
            !hasInsurance || (!insurer.isEmpty && memberID.count >= 6)
        case .review:
            consent
        }
    }

    var progress: Double { Double(step.rawValue + 1) / Double(IntakeStep.allCases.count) }

    func next() {
        guard let next = IntakeStep(rawValue: step.rawValue + 1) else { return }
        step = next
    }

    func back() {
        guard let previous = IntakeStep(rawValue: step.rawValue - 1) else { return }
        step = previous
    }

    func submit() async {
        isSubmitting = true
        try? await Task.sleep(for: .seconds(1.2))
        submittedReference = "INT-" + String(Int.random(in: 100_000...999_999))
        isSubmitting = false
    }
}

// MARK: - Screen

struct ClinicIntake: View {
    @State private var model = IntakeModel()

    var body: some View {
        NavigationStack {
            Group {
                if let reference = model.submittedReference {
                    SubmittedView(name: model.fullName, reference: reference)
                } else {
                    VStack(spacing: 0) {
                        StepHeader(model: model)
                        stepContent
                        footer
                    }
                }
            }
            .navigationTitle("Check-in")
            .navigationBarTitleDisplayMode(.inline)
            .animation(.snappy, value: model.step)
        }
    }

    @ViewBuilder private var stepContent: some View {
        switch model.step {
        case .about: AboutStep(model: model).transition(.push(from: .trailing))
        case .symptoms: SymptomsStep(model: model).transition(.push(from: .trailing))
        case .insurance: InsuranceStep(model: model).transition(.push(from: .trailing))
        case .review: ReviewStep(model: model).transition(.push(from: .trailing))
        }
    }

    private var footer: some View {
        HStack(spacing: 12) {
            if model.step != .about {
                Button("Back") { model.back() }
                    .buttonStyle(.bordered)
                    .controlSize(.large)
            }
            Button {
                if model.step == .review {
                    Task { await model.submit() }
                } else {
                    model.next()
                }
            } label: {
                Group {
                    if model.isSubmitting {
                        ProgressView()
                    } else {
                        Text(model.step == .review ? "Submit check-in" : "Continue")
                    }
                }
                .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.large)
            .disabled(!model.canAdvance || model.isSubmitting)
        }
        .padding()
        .background(.bar)
    }
}

struct StepHeader: View {
    let model: IntakeModel

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Step \(model.step.rawValue + 1) of \(IntakeStep.allCases.count)")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
            Text(model.step.title)
                .font(.title2.bold())
            ProgressView(value: model.progress)
                .tint(.teal)
                .accessibilityLabel("Progress")
                .accessibilityValue("Step \(model.step.rawValue + 1) of \(IntakeStep.allCases.count)")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding()
    }
}

// MARK: - Steps

struct AboutStep: View {
    @Bindable var model: IntakeModel

    var body: some View {
        Form {
            Section {
                TextField("Full legal name", text: $model.fullName)
                    .textContentType(.name)
                DatePicker("Date of birth", selection: $model.birthDate, in: ...Date.now, displayedComponents: .date)
                TextField("Mobile number", text: $model.phone)
                    .keyboardType(.phonePad)
                    .textContentType(.telephoneNumber)
            } footer: {
                Text("We'll text you when a room is ready.")
            }
        }
    }
}

struct SymptomsStep: View {
    @Bindable var model: IntakeModel
    private let columns = [GridItem(.adaptive(minimum: 150), spacing: 10)]

    var body: some View {
        Form {
            Section("What are you experiencing?") {
                LazyVGrid(columns: columns, spacing: 10) {
                    ForEach(Symptom.allCases) { symptom in
                        let selected = model.symptoms.contains(symptom)
                        Button {
                            if selected { model.symptoms.remove(symptom) } else { model.symptoms.insert(symptom) }
                        } label: {
                            Label(symptom.rawValue, systemImage: symptom.symbol)
                                .font(.subheadline)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(10)
                                .background(selected ? Color.teal.opacity(0.2) : Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10))
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(selected ? Color.teal : .clear, lineWidth: 1.5))
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(selected ? .isSelected : [])
                    }
                }
                .padding(.vertical, 4)
            }
            Section("Severity") {
                VStack(alignment: .leading) {
                    Slider(value: $model.severity, in: 1...10, step: 1) {
                        Text("Severity")
                    } minimumValueLabel: { Text("1") } maximumValueLabel: { Text("10") }
                    Text("\(Int(model.severity)) — \(model.severity >= 8 ? "Severe" : model.severity >= 5 ? "Moderate" : "Mild")")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                Stepper("Started \(model.daysSinceOnset) day\(model.daysSinceOnset == 1 ? "" : "s") ago", value: $model.daysSinceOnset, in: 0...60)
            }
            Section("Anything else?") {
                TextField("Medications, allergies, recent travel…", text: $model.notes, axis: .vertical)
                    .lineLimit(3...6)
            }
            if model.symptoms.contains(.shortnessOfBreath) && model.severity >= 8 {
                Section {
                    Label("If you have severe trouble breathing, tell the front desk now or call 911.", systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.red)
                }
            }
        }
    }
}

struct InsuranceStep: View {
    @Bindable var model: IntakeModel
    private let insurers = ["Aetna", "Blue Shield", "Cigna", "Kaiser Permanente", "UnitedHealthcare"]

    var body: some View {
        Form {
            Toggle("I have health insurance", isOn: $model.hasInsurance)
            if model.hasInsurance {
                Section("Coverage") {
                    Picker("Provider", selection: $model.insurer) {
                        Text("Select").tag("")
                        ForEach(insurers, id: \.self) { Text($0).tag($0) }
                    }
                    TextField("Member ID", text: $model.memberID)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                }
            } else {
                Section {
                    Text("Self-pay visits start at $145. Ask about our sliding-scale program at the desk.")
                        .foregroundStyle(.secondary)
                }
            }
        }
    }
}

struct ReviewStep: View {
    @Bindable var model: IntakeModel

    var body: some View {
        Form {
            Section("Patient") {
                LabeledContent("Name", value: model.fullName)
                LabeledContent("Born", value: model.birthDate.formatted(date: .long, time: .omitted))
                LabeledContent("Phone", value: model.phone)
            }
            Section("Visit") {
                LabeledContent("Symptoms", value: model.symptoms.map(\.rawValue).sorted().formatted(.list(type: .and)))
                LabeledContent("Severity", value: "\(Int(model.severity)) / 10")
                LabeledContent("Coverage", value: model.hasInsurance ? model.insurer : "Self-pay")
            }
            Section {
                Toggle("I confirm this information is accurate and consent to treatment.", isOn: $model.consent)
            }
        }
    }
}

struct SubmittedView: View {
    let name: String
    let reference: String

    var body: some View {
        ContentUnavailableView {
            Label("You're checked in", systemImage: "checkmark.seal.fill")
                .foregroundStyle(.teal)
        } description: {
            Text("Thanks, \(name.components(separatedBy: " ").first ?? name). Estimated wait is about 20 minutes. Reference \(reference).")
        }
    }
}

#Preview {
    ClinicIntake()
}
