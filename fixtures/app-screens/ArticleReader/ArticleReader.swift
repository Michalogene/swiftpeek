import SwiftUI

struct Article {
    let title: String
    let author: String
    let published: Date
    let paragraphs: [LocalizedStringKey]
    let quote: AttributedString
    let markdown: String
}

extension Article {
    static let sample = Article(
        title: "The Quiet Return of the Night Train",
        author: "Inès Carvalho",
        published: Date(timeIntervalSince1970: 1_748_600_000),
        paragraphs: [
            "Ten years ago, sleeper trains were **a dying breed**. Today there are *more* of them than at any time since the 1990s, and the new ones are ***fully booked*** for months.",
            "The numbers come from the [European Rail Agency](https://example.org/rail): 46 routes, ~~28~~ 31 operators, and one stubborn idea. The code `EN 40467` still runs from Vienna to Paris.",
        ],
        quote: {
            var string = AttributedString("You fall asleep in one language and wake up in another.")
            string.font = .system(.title3, design: .serif).italic()
            if let range = string.range(of: "wake up") {
                string[range].foregroundColor = .orange
                string[range].underlineStyle = .single
            }
            return string
        }(),
        markdown: "**Tip:** book the *upper berth*. It is `12 cm` longer and nobody climbs over you."
    )
}

struct ArticleReaderView: View {
    let article = Article.sample
    @State private var textSize: Double = 17
    @State private var isBookmarked = true
    @State private var showSettings = false
    @ScaledMetric(relativeTo: .body) private var lineSpacing = 6

    private var tip: AttributedString {
        (try? AttributedString(markdown: article.markdown)) ?? AttributedString(article.markdown)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    cover
                    Text("TRAVEL")
                        .font(.caption.weight(.bold))
                        .tracking(2)
                        .foregroundStyle(.orange)
                    Text(article.title)
                        .font(.system(.largeTitle, design: .serif, weight: .bold))
                        .fixedSize(horizontal: false, vertical: true)
                    byline
                    Divider()
                    ForEach(article.paragraphs.indices, id: \.self) { index in
                        Text(article.paragraphs[index])
                            .font(.system(size: textSize, design: .serif))
                            .lineSpacing(lineSpacing)
                    }
                    pullQuote
                    Text(tip)
                        .padding()
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(.orange.opacity(0.1), in: .rect(cornerRadius: 12))
                        .tint(.orange)
                }
                .padding(.horizontal, 20)
            }
            .contentMargins(.bottom, 24, for: .scrollContent)
            .toolbar {
                ToolbarItemGroup(placement: .primaryAction) {
                    Button("Text size", systemImage: "textformat.size") { showSettings = true }
                    Button("Bookmark", systemImage: isBookmarked ? "bookmark.fill" : "bookmark") { isBookmarked.toggle() }
                    ShareLink(item: URL(string: "https://example.org/night-train")!)
                }
            }
            .toolbarBackground(.visible, for: .navigationBar)
            .navigationBarTitleDisplayMode(.inline)
            .popover(isPresented: $showSettings) {
                Slider(value: $textSize, in: 13...24, step: 1) {
                    Text("Text size")
                } minimumValueLabel: {
                    Text("A").font(.caption)
                } maximumValueLabel: {
                    Text("A").font(.title2)
                }
                .padding()
                .presentationCompactAdaptation(.popover)
            }
        }
    }

    private var cover: some View {
        ZStack {
            LinearGradient(
                stops: [.init(color: .indigo, location: 0), .init(color: .purple, location: 0.55), .init(color: .orange, location: 1)],
                startPoint: .top, endPoint: .bottom
            )
            ForEach(0..<24, id: \.self) { index in
                Circle()
                    .fill(.white.opacity(0.7))
                    .frame(width: CGFloat(index % 3 + 1))
                    .position(x: CGFloat((index * 73) % 360), y: CGFloat((index * 37) % 110))
            }
            Image(systemName: "train.side.front.car")
                .font(.system(size: 64))
                .foregroundStyle(.white)
                .offset(y: 40)
        }
        .frame(height: 200)
        .clipShape(.rect(cornerRadius: 18))
    }

    private var byline: some View {
        HStack {
            Circle()
                .fill(.orange.gradient)
                .frame(width: 36, height: 36)
                .overlay { Text("IC").font(.caption.bold()).foregroundStyle(.white) }
            VStack(alignment: .leading) {
                Text("By \(article.author)").font(.subheadline.weight(.semibold))
                Text("\(article.published, format: .dateTime.day().month(.abbreviated).year()) · 6 min read")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("Follow") {}
                .buttonStyle(.bordered)
                .controlSize(.small)
                .tint(.orange)
        }
    }

    private var pullQuote: some View {
        HStack(spacing: 16) {
            RoundedRectangle(cornerRadius: 2).fill(.orange).frame(width: 4)
            Text(article.quote)
        }
        .fixedSize(horizontal: false, vertical: true)
        .padding(.vertical, 4)
    }
}

#Preview {
    ArticleReaderView()
}
