import SwiftUI

struct FlowLayout: Layout {
    var spacing: CGFloat = 10

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(proposal: proposal, subviews: subviews)
        let height = rows.last.map { $0.y + $0.height } ?? 0
        return CGSize(width: proposal.width ?? rows.map(\.width).max() ?? 0, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for row in arrange(proposal: proposal, subviews: subviews) {
            var x = bounds.minX + (bounds.width - row.width) / 2
            for index in row.indices {
                let size = subviews[index].sizeThatFits(.unspecified)
                subviews[index].place(at: CGPoint(x: x, y: bounds.minY + row.y), anchor: .topLeading, proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
        }
    }

    private struct Row {
        var indices: [Int] = []
        var y: CGFloat = 0
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func arrange(proposal: ProposedViewSize, subviews: Subviews) -> [Row] {
        let maxWidth = proposal.width ?? .infinity
        var rows: [Row] = [Row()]
        for index in subviews.indices {
            let size = subviews[index].sizeThatFits(.unspecified)
            if !rows[rows.endIndex - 1].indices.isEmpty,
               rows[rows.endIndex - 1].width + spacing + size.width > maxWidth {
                let previous = rows[rows.endIndex - 1]
                rows.append(Row(y: previous.y + previous.height + spacing))
            }
            let isFirst = rows[rows.endIndex - 1].indices.isEmpty
            rows[rows.endIndex - 1].indices.append(index)
            rows[rows.endIndex - 1].width += size.width + (isFirst ? 0 : spacing)
            rows[rows.endIndex - 1].height = max(rows[rows.endIndex - 1].height, size.height)
        }
        return rows
    }
}

struct ChunkyButtonStyle: ButtonStyle {
    var color: Color = .green
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .textCase(.uppercase)
            .foregroundStyle(isEnabled ? .white : .secondary)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 15)
            .background {
                ZStack {
                    RoundedRectangle(cornerRadius: 16)
                        .fill(isEnabled ? color.mix(with: .black, by: 0.25) : Color(.systemGray4))
                        .offset(y: configuration.isPressed ? 0 : 4)
                    RoundedRectangle(cornerRadius: 16)
                        .fill(isEnabled ? color : Color(.systemGray5))
                }
            }
            .offset(y: configuration.isPressed ? 4 : 0)
    }
}

extension ButtonStyle where Self == ChunkyButtonStyle {
    static var chunky: ChunkyButtonStyle { .init() }
    static func chunky(_ color: Color) -> ChunkyButtonStyle { .init(color: color) }
}

struct LanguageLessonView: View {
    struct Word: Identifiable, Hashable {
        let id: Int
        let text: String
    }

    @State private var bank = ["le", "mange", "Une", "fille", "pomme", "garçon", "une"].enumerated().map { Word(id: $0.offset, text: $0.element) }
    @State private var answer: [Word] = [Word(id: 10, text: "La"), Word(id: 11, text: "petite")]
    @State private var hearts = 4
    @AppStorage("streak") private var streak = 12

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            topBar
            Text("Translate this sentence")
                .font(.title.bold())
            prompt
            answerArea
            FlowLayout(spacing: 10) {
                ForEach(bank) { word in
                    WordChip(word: word.text) {
                        withAnimation(.snappy) {
                            bank.removeAll { $0 == word }
                            answer.append(word)
                        }
                    }
                }
            }
            Spacer()
            Button("Check") {}
                .buttonStyle(.chunky)
                .disabled(answer.isEmpty)
            Button("Can't listen now") {}
                .frame(maxWidth: .infinity)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(.secondary)
        }
        .padding(20)
    }

    private var topBar: some View {
        HStack(spacing: 14) {
            Image(systemName: "xmark").font(.title3.bold()).foregroundStyle(.secondary)
            ProgressView(value: 0.45)
                .progressViewStyle(ChunkyProgressStyle())
            Label("\(hearts)", systemImage: "heart.fill")
                .font(.headline)
                .foregroundStyle(.red)
            Text("🔥 \(streak)").font(.headline).foregroundStyle(.orange)
        }
    }

    private var prompt: some View {
        HStack(alignment: .bottom, spacing: 12) {
            Text("🦉").font(.system(size: 76))
            HStack {
                Image(systemName: "speaker.wave.2.fill").foregroundStyle(.blue)
                Text("The little girl eats an apple")
                    .underline(pattern: .dot, color: .secondary)
            }
            .padding(14)
            .overlay {
                UnevenRoundedRectangle(topLeadingRadius: 16, bottomLeadingRadius: 2, bottomTrailingRadius: 16, topTrailingRadius: 16)
                    .strokeBorder(Color(.systemGray4), lineWidth: 2)
            }
        }
    }

    private var answerArea: some View {
        VStack(spacing: 0) {
            HStack {
                ForEach(answer) { word in
                    WordChip(word: word.text) {
                        answer.removeAll { $0.id == word.id }
                        bank.append(word)
                    }
                }
                Spacer()
            }
            .frame(minHeight: 60)
            Divider()
            Color.clear.frame(height: 60)
            Divider()
        }
    }
}

struct WordChip: View {
    let word: String
    var action: () -> Void

    var body: some View {
        Button(word, action: action)
            .buttonStyle(.plain)
            .font(.body.weight(.medium))
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .background(
                RoundedRectangle(cornerRadius: 12)
                    .fill(.background)
                    .stroke(Color(.systemGray4), lineWidth: 1.5)
                    .shadow(color: Color(.systemGray4), radius: 0, y: 2)
            )
    }
}

struct ChunkyProgressStyle: ProgressViewStyle {
    func makeBody(configuration: Configuration) -> some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Capsule().fill(Color(.systemGray5))
                Capsule()
                    .fill(.green)
                    .frame(width: geometry.size.width * (configuration.fractionCompleted ?? 0))
                    .overlay(alignment: .top) {
                        Capsule().fill(.white.opacity(0.3)).frame(height: 4).padding(.horizontal, 8).padding(.top, 4)
                    }
            }
        }
        .frame(height: 16)
    }
}

#Preview {
    LanguageLessonView()
}
