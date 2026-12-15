import SwiftUI

struct Post: Identifiable, Hashable {
    let id: Int
    let author: String
    let text: String
}

@Observable
@MainActor
final class FeedModel {
    var posts: [Post] = []
    var status = "Loading…"
    var refreshes = 0

    func load() async {
        status = "Loading…"
        async let first = fetchPage(1)
        async let second = fetchPage(2)
        let pages = await [first, second]
        posts = pages.flatMap { $0 }
        status = "\(posts.count) posts"
    }

    func refresh() async {
        refreshes += 1
        try? await Task.sleep(for: .milliseconds(400))
        posts.insert(Post(id: 100 + refreshes, author: "Nora", text: "Fresh post #\(refreshes)"), at: 0)
        status = "\(posts.count) posts · refreshed \(refreshes)×"
    }

    private func fetchPage(_ page: Int) async -> [Post] {
        try? await Task.sleep(nanoseconds: UInt64(page) * 300_000_000)
        return (1...3).map { i in
            let id = (page - 1) * 3 + i
            return Post(id: id, author: ["Ava", "Ben", "Chloé"][i - 1], text: "Post \(id) from page \(page)")
        }
    }
}

struct AsyncFeedView: View {
    @State private var model = FeedModel()

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(model.posts) { post in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(post.author).font(.headline)
                            Text(post.text).foregroundStyle(.secondary)
                        }
                        .accessibilityIdentifier("post-\(post.id)")
                    }
                } header: {
                    Text(model.status).accessibilityIdentifier("status")
                }
            }
            .overlay {
                if model.posts.isEmpty {
                    ProgressView()
                }
            }
            .task { await model.load() }
            .refreshable { await model.refresh() }
            .navigationTitle("Feed")
        }
    }
}

#Preview {
    AsyncFeedView()
}
