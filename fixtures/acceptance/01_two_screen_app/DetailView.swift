import SwiftUI

struct DetailView: View {
    let item: TaskItem
    @State private var isDone = false
    @State private var likes = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text(item.title)
                .font(.largeTitle)
                .bold()
                .accessibilityIdentifier("detailTitle")

            Toggle("Done", isOn: $isDone)
                .accessibilityIdentifier("doneToggle")

            Text(isDone ? "Completed" : "In progress")
                .foregroundStyle(isDone ? Color.green : Color.secondary)
                .accessibilityIdentifier("statusLabel")

            HStack(spacing: 12) {
                Button("Like") {
                    likes += 1
                }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("likeButton")

                Text(likes == 1 ? "1 like" : "\(likes) likes")
                    .accessibilityIdentifier("likesLabel")
            }

            Spacer()
        }
        .padding()
        .navigationTitle("Detail")
        .navigationBarTitleDisplayMode(.inline)
    }
}

#Preview("Detail") {
    NavigationStack {
        DetailView(item: TaskItem(id: 1, title: "Buy milk"))
    }
}
