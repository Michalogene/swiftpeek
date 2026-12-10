import SwiftUI

struct TaskItem: Identifiable, Hashable {
    let id: Int
    var title: String
}

struct ContentView: View {
    @State private var draft = ""
    @State private var items: [TaskItem] = [
        TaskItem(id: 1, title: "Buy milk"),
        TaskItem(id: 2, title: "Call Alice"),
    ]
    @State private var nextID = 3

    private var trimmedDraft: String {
        draft.trimmingCharacters(in: .whitespaces)
    }

    var body: some View {
        NavigationStack {
            List {
                Section("New task") {
                    TextField("Title", text: $draft)
                        .accessibilityIdentifier("titleField")
                        .onSubmit(addItem)
                    Button("Add") {
                        addItem()
                    }
                    .disabled(trimmedDraft.isEmpty)
                    .accessibilityIdentifier("addButton")
                }

                Section("Tasks (\(items.count))") {
                    ForEach(items) { item in
                        NavigationLink {
                            DetailView(item: item)
                        } label: {
                            Text(item.title)
                        }
                    }
                }
            }
            .navigationTitle("Tasks")
        }
    }

    private func addItem() {
        guard !trimmedDraft.isEmpty else { return }
        items.append(TaskItem(id: nextID, title: trimmedDraft))
        nextID += 1
        draft = ""
    }
}

#Preview {
    ContentView()
}
