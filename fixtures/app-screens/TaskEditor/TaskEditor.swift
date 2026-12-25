import SwiftUI

enum TaskPriority: Int, CaseIterable, Identifiable, CustomStringConvertible {
    case low = 1, medium, high

    var id: Int { rawValue }
    var description: String {
        switch self {
        case .low: "Low"
        case .medium: "Medium"
        case .high: "High"
        }
    }
    var color: Color {
        switch self {
        case .low: .gray
        case .medium: .yellow
        case .high: .red
        }
    }
}

struct Subtask: Identifiable {
    let id = UUID()
    var title: String
    var isDone: Bool
}

struct TaskDraft {
    var title = "Prepare the spring launch"
    var notes = ""
    var priority = TaskPriority.high
    var hasDueDate = true
    var dueDate = Calendar.current.date(byAdding: .day, value: 3, to: .now) ?? .now
    var estimate = 4
    var repeats = "Never"
    var assignees = ["Ada", "Linus", "Grace"]
    var tags: [String] = ["launch", "marketing"]
    var color = Color.indigo
    var subtasks = [
        Subtask(title: "Write the announcement", isDone: true),
        Subtask(title: "Record the demo", isDone: false),
        Subtask(title: "Schedule posts", isDone: false),
    ]

    var progress: Double {
        guard !subtasks.isEmpty else { return 0 }
        return Double(subtasks.filter(\.isDone).count) / Double(subtasks.count)
    }

    var isValid: Bool { !title.trimmingCharacters(in: .whitespaces).isEmpty }
}

struct TaskEditorView: View {
    private enum Field: Hashable { case title, notes, subtask(UUID) }

    @State private var draft = TaskDraft()
    @State private var isAdvancedExpanded = true
    @State private var confirmDiscard = false
    @FocusState private var focus: Field?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Title", text: $draft.title)
                        .font(.headline)
                        .focused($focus, equals: .title)
                        .submitLabel(.next)
                        .onSubmit { focus = .notes }
                    TextField("Notes", text: $draft.notes, prompt: Text("Add some context…"), axis: .vertical)
                        .lineLimit(3, reservesSpace: true)
                        .focused($focus, equals: .notes)
                }

                Section("Schedule") {
                    Toggle(isOn: $draft.hasDueDate.animation()) {
                        Label("Due date", systemImage: "calendar")
                    }
                    if draft.hasDueDate {
                        DatePicker("Due", selection: $draft.dueDate, in: Date.now..., displayedComponents: [.date, .hourAndMinute])
                    }
                    Picker("Repeat", selection: $draft.repeats) {
                        ForEach(["Never", "Daily", "Weekly", "Monthly"], id: \.self, content: Text.init)
                    }
                    Stepper(value: $draft.estimate, in: 1...40) {
                        LabeledContent("Estimate", value: "^[\(draft.estimate) hour](inflect: true)")
                    }
                }

                Section {
                    Picker("Priority", selection: $draft.priority) {
                        ForEach(TaskPriority.allCases) { priority in
                            Text(priority.description).tag(priority)
                        }
                    }
                    .pickerStyle(.segmented)
                    .listRowSeparator(.hidden)

                    LabeledContent("Assignees") {
                        HStack(spacing: -10) {
                            ForEach(draft.assignees, id: \.self) { name in
                                Text(name.prefix(1))
                                    .font(.caption.bold())
                                    .foregroundStyle(.white)
                                    .frame(width: 30, height: 30)
                                    .background(Color.indigo.gradient, in: .circle)
                                    .overlay(Circle().stroke(Color(.secondarySystemGroupedBackground), lineWidth: 2))
                            }
                        }
                    }
                    ColorPicker("Color", selection: $draft.color, supportsOpacity: false)
                } header: {
                    Text("Details")
                } footer: {
                    Text("High priority tasks send a reminder **one hour** before they are due.")
                }

                Section {
                    ForEach($draft.subtasks) { $subtask in
                        HStack {
                            Button {
                                subtask.isDone.toggle()
                            } label: {
                                Image(systemName: subtask.isDone ? "checkmark.circle.fill" : "circle")
                                    .foregroundStyle(subtask.isDone ? AnyShapeStyle(.tint) : AnyShapeStyle(.tertiary))
                                    .imageScale(.large)
                            }
                            .buttonStyle(.plain)
                            TextField("Subtask", text: $subtask.title)
                                .strikethrough(subtask.isDone)
                                .foregroundStyle(subtask.isDone ? .secondary : .primary)
                        }
                    }
                    .onDelete { draft.subtasks.remove(atOffsets: $0) }
                    .onMove { draft.subtasks.move(fromOffsets: $0, toOffset: $1) }
                    Button("Add subtask", systemImage: "plus.circle.fill") {
                        draft.subtasks.append(Subtask(title: "", isDone: false))
                    }
                } header: {
                    HStack {
                        Text("Subtasks")
                        Spacer()
                        ProgressView(value: draft.progress)
                            .frame(width: 80)
                        Text(draft.progress, format: .percent.precision(.fractionLength(0)))
                    }
                }

                DisclosureGroup("Advanced", isExpanded: $isAdvancedExpanded) {
                    LabeledContent("Created", value: Date.now, format: .dateTime.day().month().hour().minute())
                    LabeledContent("Tags", value: draft.tags, format: .list(type: .and))
                }

                Button("Delete task", role: .destructive) { confirmDiscard = true }
                    .frame(maxWidth: .infinity)
            }
            .navigationTitle("Edit Task")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") { dismiss() }
                        .disabled(!draft.isValid)
                }
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("Done") { focus = nil }
                }
            }
            .confirmationDialog("Delete this task?", isPresented: $confirmDiscard, titleVisibility: .visible) {
                Button("Delete", role: .destructive) { dismiss() }
            } message: {
                Text("This cannot be undone.")
            }
            .interactiveDismissDisabled()
        }
        .tint(draft.color)
    }
}

#Preview {
    TaskEditorView()
}
