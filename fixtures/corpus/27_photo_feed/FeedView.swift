import SwiftUI

struct Post: Identifiable {
    let id: Int
    let author: String
    let handle: String
    let caption: String
    let hue: Double
    var likes: Int
    var liked = false
    var saved = false
}

struct PostCard: View {
    @Binding var post: Post

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                Circle()
                    .fill(Color(hue: post.hue, saturation: 0.5, brightness: 0.9))
                    .frame(width: 36, height: 36)
                    .overlay {
                        Text(String(post.author.prefix(1)))
                            .font(.headline)
                            .foregroundStyle(.white)
                    }
                VStack(alignment: .leading, spacing: 0) {
                    Text(post.author).font(.subheadline.weight(.semibold))
                    Text("@\(post.handle)").font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Image(systemName: "ellipsis")
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal)

            RoundedRectangle(cornerRadius: 0)
                .fill(
                    LinearGradient(
                        colors: [
                            Color(hue: post.hue, saturation: 0.6, brightness: 0.95),
                            Color(hue: post.hue + 0.1, saturation: 0.7, brightness: 0.7),
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )
                .aspectRatio(4 / 3, contentMode: .fit)
                .overlay(alignment: .bottomTrailing) {
                    Image(systemName: "photo")
                        .font(.largeTitle)
                        .foregroundStyle(.white.opacity(0.7))
                        .padding()
                }

            HStack(spacing: 18) {
                Button {
                    post.liked.toggle()
                    post.likes += post.liked ? 1 : -1
                } label: {
                    Image(systemName: post.liked ? "heart.fill" : "heart")
                        .foregroundStyle(post.liked ? .red : .primary)
                }
                Image(systemName: "bubble.right")
                Image(systemName: "paperplane")
                Spacer()
                Button {
                    post.saved.toggle()
                } label: {
                    Image(systemName: post.saved ? "bookmark.fill" : "bookmark")
                }
            }
            .font(.title3)
            .buttonStyle(.plain)
            .padding(.horizontal)

            Text("\(post.likes) likes")
                .font(.subheadline.bold())
                .padding(.horizontal)
            (Text(post.author).bold() + Text(" ") + Text(post.caption))
                .font(.subheadline)
                .lineLimit(2)
                .padding(.horizontal)
        }
    }
}

struct FeedView: View {
    @State private var posts = [
        Post(id: 1, author: "Maya", handle: "maya.draws", caption: "Morning light over the harbour, just before the ferries start.", hue: 0.58, likes: 128),
        Post(id: 2, author: "Theo", handle: "theo_cooks", caption: "Third attempt at sourdough. The crumb finally opened up!", hue: 0.08, likes: 342),
        Post(id: 3, author: "Ines", handle: "ines.runs", caption: "Trail run, 14 km, two very muddy shoes.", hue: 0.33, likes: 57),
    ]

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(spacing: 24) {
                    ForEach($posts) { $post in
                        PostCard(post: $post)
                    }
                }
                .padding(.vertical)
            }
            .navigationTitle("Feed")
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}

#Preview {
    FeedView()
}
