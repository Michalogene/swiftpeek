import SwiftUI
import Observation

struct Todo: Identifiable {
    let id: Int
    var title: String
    var isDone = false
}

@Observable
final class TodoStore {
    var todos: [Todo] = [
        Todo(id: 1, title: "Write release notes"),
        Todo(id: 2, title: "Review pull request", isDone: true),
        Todo(id: 3, title: "Plan sprint"),
    ]
    private var nextID = 4

    var remaining: Int {
        todos.filter { !$0.isDone }.count
    }

    func add(_ title: String) {
        todos.append(Todo(id: nextID, title: title))
        nextID += 1
    }

    func toggle(_ todo: Todo) {
        guard let index = todos.firstIndex(where: { $0.id == todo.id }) else { return }
        todos[index].isDone.toggle()
    }

    func delete(at offsets: IndexSet) {
        todos.remove(atOffsets: offsets)
    }
}

struct TodoListView: View {
    @State private var store = TodoStore()
    @State private var isAdding = false

    var body: some View {
        NavigationStack {
            List {
                ForEach(store.todos) { todo in
                    TodoRow(todo: todo) {
                        store.toggle(todo)
                    }
                    .swipeActions {
                        Button("Delete", role: .destructive) {
                            if let index = store.todos.firstIndex(where: { $0.id == todo.id }) {
                                store.delete(at: IndexSet(integer: index))
                            }
                        }
                    }
                }
                .onDelete(perform: store.delete)
            }
            .listStyle(.plain)
            .navigationTitle("Todos")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    EditButton()
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Add", systemImage: "plus") {
                        isAdding = true
                    }
                }
                ToolbarItem(placement: .bottomBar) {
                    Text("\(store.remaining) remaining")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
            .sheet(isPresented: $isAdding) {
                AddTodoSheet { title in
                    store.add(title)
                }
            }
        }
    }
}

struct TodoRow: View {
    let todo: Todo
    let onToggle: () -> Void

    var body: some View {
        Button(action: onToggle) {
            HStack {
                Image(systemName: todo.isDone ? "checkmark.circle.fill" : "circle")
                    .foregroundStyle(todo.isDone ? Color.green : Color.secondary)
                    .imageScale(.large)
                Text(todo.title)
                    .strikethrough(todo.isDone)
                    .foregroundStyle(todo.isDone ? .secondary : .primary)
            }
        }
        .buttonStyle(.plain)
    }
}

struct AddTodoSheet: View {
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    let onAdd: (String) -> Void

    var body: some View {
        NavigationStack {
            Form {
                TextField("What needs doing?", text: $title)
            }
            .navigationTitle("New Todo")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Add") {
                        onAdd(title)
                        dismiss()
                    }
                    .disabled(title.isEmpty)
                }
            }
        }
        .presentationDetents([.medium])
    }
}

#Preview {
    TodoListView()
}
