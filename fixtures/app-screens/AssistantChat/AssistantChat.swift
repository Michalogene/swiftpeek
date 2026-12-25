import SwiftUI

struct AssistantMessage: Identifiable, Equatable {
    enum Role { case user, assistant }
    enum Block: Hashable {
        case text(String)
        case code(language: String, String)
        case bullets([String])
    }

    let id = UUID()
    let role: Role
    let blocks: [Block]
}

extension AssistantMessage {
    static let samples: [AssistantMessage] = [
        .init(role: .user, blocks: [.text("How do I debounce a search field in SwiftUI?")]),
        .init(role: .assistant, blocks: [
            .text("Great question! The **simplest** approach is the `task(id:)` modifier: it *cancels* the previous task each time the value changes."),
            .code(language: "swift", """
            .task(id: query) {
                try? await Task.sleep(for: .milliseconds(300))
                guard !Task.isCancelled else { return }
                await search(query)
            }
            """),
            .bullets([
                "**No Combine** needed",
                "Works with `@Observable` models",
                "See the [documentation](https://developer.apple.com/documentation/swiftui) for more",
            ]),
        ]),
        .init(role: .user, blocks: [.text("Nice 🙌 And if I want to ~~cancel~~ pause it?")]),
    ]
}

struct AssistantChatView: View {
    @State private var messages = AssistantMessage.samples
    @State private var draft = ""
    @State private var isThinking = true
    @FocusState private var isComposerFocused: Bool

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(spacing: 18) {
                        ForEach(messages) { message in
                            MessageView(message: message)
                                .id(message.id)
                                .transition(.move(edge: .bottom).combined(with: .opacity))
                        }
                        if isThinking {
                            ThinkingIndicator()
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                    .padding()
                }
                .defaultScrollAnchor(.bottom)
                .scrollDismissesKeyboard(.interactively)
                .onChange(of: messages.count) {
                    withAnimation { proxy.scrollTo(messages.last?.id, anchor: .bottom) }
                }
            }
            .safeAreaInset(edge: .bottom) { composer }
            .navigationTitle("Assistant")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    Menu {
                        Button("Fast") {}
                        Button("Thorough") {}
                    } label: {
                        HStack(spacing: 4) {
                            Text("Assistant").fontWeight(.semibold)
                            Text("Pro").foregroundStyle(.secondary)
                            Image(systemName: "chevron.down").font(.caption2.bold()).foregroundStyle(.tertiary)
                        }
                    }
                    .tint(.primary)
                }
                ToolbarItem(placement: .topBarLeading) {
                    Button("History", systemImage: "sidebar.left") {}
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("New chat", systemImage: "square.and.pencil") { messages.removeAll() }
                }
            }
        }
    }

    private var composer: some View {
        HStack(alignment: .bottom, spacing: 10) {
            Button("Attach", systemImage: "plus") {}
                .labelStyle(.iconOnly)
                .frame(width: 36, height: 36)
                .background(.quaternary, in: .circle)
                .foregroundStyle(.primary)

            TextField("Ask anything", text: $draft, axis: .vertical)
                .lineLimit(1...5)
                .focused($isComposerFocused)
                .padding(.vertical, 8)

            Button(action: send) {
                Image(systemName: draft.isEmpty ? "waveform" : "arrow.up")
                    .fontWeight(.bold)
                    .foregroundStyle(Color(.systemBackground))
                    .frame(width: 36, height: 36)
                    .background(Color.primary, in: Circle())
                    .contentTransition(.symbolEffect(.replace))
            }
        }
        .padding(8)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 28))
        .overlay(RoundedRectangle(cornerRadius: 28).stroke(.separator, lineWidth: 0.5))
        .padding(.horizontal)
        .padding(.bottom, 8)
    }

    private func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        messages.append(.init(role: .user, blocks: [.text(text)]))
        draft = ""
    }
}

struct MessageView: View {
    let message: AssistantMessage

    var body: some View {
        switch message.role {
        case .user:
            VStack(alignment: .trailing) {
                ForEach(message.blocks, id: \.self) { BlockView(block: $0) }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(Color(.secondarySystemBackground), in: .rect(cornerRadius: 20))
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(.leading, 48)
        case .assistant:
            VStack(alignment: .leading, spacing: 12) {
                ForEach(message.blocks, id: \.self) { BlockView(block: $0) }
                HStack(spacing: 18) {
                    ForEach(["doc.on.doc", "hand.thumbsup", "hand.thumbsdown", "arrow.clockwise"], id: \.self) {
                        Image(systemName: $0)
                    }
                }
                .font(.footnote)
                .foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

struct BlockView: View {
    let block: AssistantMessage.Block

    var body: some View {
        switch block {
        case .text(let string):
            Text(.init(string))
                .lineSpacing(3)
        case let .code(language, source):
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    Text(language)
                    Spacer()
                    Label("Copy", systemImage: "doc.on.doc")
                }
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(Color(.tertiarySystemFill))
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(source)
                        .font(.system(.footnote, design: .monospaced))
                        .padding(12)
                }
            }
            .background(Color(.secondarySystemBackground))
            .clipShape(.rect(cornerRadius: 12))
        case .bullets(let items):
            VStack(alignment: .leading, spacing: 6) {
                ForEach(items, id: \.self) { item in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("•").foregroundStyle(.secondary)
                        Text(LocalizedStringKey(item))
                    }
                }
            }
        }
    }
}

struct ThinkingIndicator: View {
    @State private var phase = 0.0

    var body: some View {
        HStack(spacing: 5) {
            ForEach(0..<3) { index in
                Circle()
                    .frame(width: 8, height: 8)
                    .opacity(0.3 + 0.7 * abs(sin(phase + Double(index) * 0.6)))
            }
        }
        .foregroundStyle(.secondary)
        .onAppear {
            withAnimation(.linear(duration: 1).repeatForever(autoreverses: false)) { phase = .pi }
        }
    }
}

#Preview {
    AssistantChatView()
}
