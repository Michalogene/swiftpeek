import SwiftUI

struct DocumentView: View {
    @State private var title = "Quarterly Report"
    @State private var isRenaming = false
    @State private var newTitle = ""
    @State private var showDeleteConfirmation = false
    @State private var isDeleted = false
    @State private var showShareError = false

    var body: some View {
        NavigationStack {
            Group {
                if isDeleted {
                    ContentUnavailableView(
                        "Document Deleted",
                        systemImage: "trash",
                        description: Text("This document was moved to Recently Deleted.")
                    )
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 12) {
                            Text(title)
                                .font(.title.bold())
                            Text("Last edited Tuesday")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                            Text(String(repeating: "Revenue grew steadily across all regions this quarter. ", count: 6))
                                .font(.body)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding()
                    }
                }
            }
            .navigationTitle("Document")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button("Share", systemImage: "square.and.arrow.up") {
                        showShareError = true
                    }
                    Menu {
                        Button("Rename", systemImage: "pencil") {
                            newTitle = title
                            isRenaming = true
                        }
                        Button("Delete", systemImage: "trash", role: .destructive) {
                            showDeleteConfirmation = true
                        }
                    } label: {
                        Image(systemName: "ellipsis.circle")
                    }
                }
            }
            .alert("Rename Document", isPresented: $isRenaming) {
                TextField("Title", text: $newTitle)
                Button("Cancel", role: .cancel) {}
                Button("Rename") {
                    title = newTitle
                }
            }
            .alert("Sharing Unavailable", isPresented: $showShareError) {
                Button("OK", role: .cancel) {}
            } message: {
                Text("Connect to the internet and try again.")
            }
            .confirmationDialog("Delete “\(title)”?", isPresented: $showDeleteConfirmation, titleVisibility: .visible) {
                Button("Delete", role: .destructive) {
                    isDeleted = true
                }
            } message: {
                Text("You can restore it from Recently Deleted for 30 days.")
            }
        }
    }
}

#Preview {
    DocumentView()
}
