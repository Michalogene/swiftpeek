import SwiftUI

struct Post: Identifiable {
    let id: Int
    let hue: Double
    let symbol: String
    let isVideo: Bool
    let likes: Int
}

struct ProfileStat: View {
    let value: Int
    let label: LocalizedStringResource

    var body: some View {
        VStack(spacing: 2) {
            Text(value.formatted(.number.notation(.compactName)))
                .font(.headline)
            Text(label)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
    }
}

struct SocialProfileView: View {
    enum Section: CaseIterable {
        case posts, reels, tagged

        var symbol: String {
            switch self {
            case .posts: "square.grid.3x3"
            case .reels: "play.rectangle"
            case .tagged: "person.crop.square"
            }
        }
    }

    @State private var section = Section.posts
    @State private var isFollowing = false
    @Namespace private var underline

    private let posts: [Post] = (0..<15).map { index in
        Post(
            id: index,
            hue: Double(index) / 15,
            symbol: ["leaf.fill", "camera.macro", "sailboat.fill", "building.2.fill", "pawprint.fill"][index % 5],
            isVideo: index.isMultiple(of: 4),
            likes: 120 * (index + 3)
        )
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    header
                    bio
                    actions
                    highlights
                }
                .padding(.horizontal)

                sectionTabs
                postGrid
            }
            .navigationTitle("mila.shoots")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu("Options", systemImage: "ellipsis") {
                        Button("Share profile", systemImage: "square.and.arrow.up") {}
                        Divider()
                        Button("Block", systemImage: "hand.raised", role: .destructive) {}
                    }
                }
            }
        }
    }

    private var header: some View {
        HStack(spacing: 20) {
            Image(systemName: "person.fill")
                .resizable()
                .scaledToFit()
                .padding(18)
                .foregroundStyle(.white)
                .frame(width: 84, height: 84)
                .background(Color.teal.gradient)
                .clipShape(Circle())
                .padding(4)
                .overlay {
                    Circle().strokeBorder(
                        AngularGradient(colors: [.pink, .orange, .yellow, .pink], center: .center),
                        lineWidth: 3
                    )
                }
            HStack {
                ProfileStat(value: 248, label: "Posts")
                ProfileStat(value: 18_420, label: "Followers")
                ProfileStat(value: 312, label: "Following")
            }
        }
    }

    private var bio: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 4) {
                Text("Mila Novák").font(.subheadline.bold())
                Image(systemName: "checkmark.seal.fill").foregroundStyle(.blue).font(.footnote)
            }
            Text("Photographer · Prague\n📷 Film only, *mostly* 35 mm\nPrints: [milanovak.example](https://milanovak.example)")
                .font(.subheadline)
        }
    }

    private var actions: some View {
        HStack {
            Button {
                withAnimation { isFollowing.toggle() }
            } label: {
                Text(isFollowing ? "Following" : "Follow")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .tint(isFollowing ? .gray : .blue)
            Button {} label: { Text("Message").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered)
            Button("Suggested", systemImage: "person.badge.plus") {}
                .labelStyle(.iconOnly)
                .buttonStyle(.bordered)
        }
        .fontWeight(.semibold)
        .controlSize(.regular)
    }

    private var highlights: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 16) {
                ForEach(["Lisbon", "Film", "Studio", "Cats", "Press"], id: \.self) { name in
                    VStack(spacing: 6) {
                        Circle()
                            .fill(Color(.systemGray5))
                            .overlay(Text(name.prefix(1)).font(.title2).foregroundStyle(.secondary))
                            .frame(width: 62, height: 62)
                            .padding(3)
                            .overlay(Circle().stroke(Color(.systemGray4), lineWidth: 1))
                        Text(name).font(.caption)
                    }
                }
            }
        }
        .scrollIndicators(.never)
    }

    private var sectionTabs: some View {
        HStack(spacing: 0) {
            ForEach(Section.allCases, id: \.self) { item in
                Button {
                    withAnimation(.smooth) { section = item }
                } label: {
                    VStack(spacing: 10) {
                        Image(systemName: item.symbol)
                            .font(.title3)
                            .foregroundStyle(section == item ? .primary : .tertiary)
                        ZStack {
                            Color.clear
                            if section == item {
                                Color.primary.matchedGeometryEffect(id: "underline", in: underline)
                            }
                        }
                        .frame(height: 1.5)
                    }
                }
                .frame(maxWidth: .infinity)
            }
        }
        .padding(.top, 8)
    }

    private var postGrid: some View {
        LazyVGrid(columns: .init(repeating: .init(.flexible(), spacing: 2), count: 3), spacing: 2) {
            ForEach(posts) { post in
                Rectangle()
                    .fill(Color(hue: post.hue, saturation: 0.45, brightness: 0.85).gradient)
                    .aspectRatio(3 / 4, contentMode: .fill)
                    .overlay {
                        Image(systemName: post.symbol)
                            .font(.largeTitle)
                            .foregroundStyle(.white.opacity(0.7))
                    }
                    .overlay(alignment: .topTrailing) {
                        if post.isVideo {
                            Image(systemName: "play.fill").font(.caption).foregroundStyle(.white).padding(8)
                        }
                    }
                    .overlay(alignment: .bottomLeading) {
                        Label("\(post.likes)", systemImage: "heart.fill")
                            .font(.caption2.bold())
                            .foregroundStyle(.white)
                            .padding(6)
                    }
            }
        }
    }
}

#Preview {
    SocialProfileView()
}
