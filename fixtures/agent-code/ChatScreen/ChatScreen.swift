import SwiftUI

enum ChatRole: Hashable {
    case user
    case assistant
}

struct ChatMessage: Identifiable, Hashable {
    let id = UUID()
    let role: ChatRole
    let text: String
    let sentAt: Date
}

@Observable
@MainActor
final class ChatStore {
    private(set) var messages: [ChatMessage]
    private(set) var isTyping = false
    var draft = ""

    private let replies = [
        "Here's a draft schedule: deck work 9 to 12 on Tuesday, admin 2 to 3 p.m.",
        "Got it. I'll remind you Monday at 7:45 a.m.",
        "Two of the decks share a template, so you can batch the layout work."
    ]
    private var replyIndex = 0

    init() {
        messages = [
            ChatMessage(role: .assistant, text: "Hi Maya, I can help you plan your week. What's on your list?", sentAt: .now.addingTimeInterval(-3600)),
            ChatMessage(role: .user, text: "Need to prep three client decks and book the dentist.", sentAt: .now.addingTimeInterval(-3500)),
            ChatMessage(role: .assistant, text: "Let's block Tuesday morning for the decks and try the dentist's online portal on Monday, since they usually open slots at 8 a.m.", sentAt: .now.addingTimeInterval(-3400))
        ]
    }

    func send() async {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        draft = ""
        messages.append(ChatMessage(role: .user, text: text, sentAt: .now))
        isTyping = true
        try? await Task.sleep(for: .seconds(1.4))
        let reply = replies[replyIndex % replies.count]
        replyIndex += 1
        isTyping = false
        messages.append(ChatMessage(role: .assistant, text: reply, sentAt: .now))
    }
}

struct ChatScreen: View {
    @State private var store = ChatStore()
    @FocusState private var inputFocused: Bool

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(spacing: 12) {
                        ForEach(store.messages) { message in
                            MessageBubble(message: message)
                                .id(message.id)
                        }
                        if store.isTyping {
                            TypingIndicator()
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .id("typing")
                        }
                    }
                    .padding(.horizontal)
                    .padding(.vertical, 12)
                }
                .defaultScrollAnchor(.bottom)
                .scrollDismissesKeyboard(.interactively)
                .onChange(of: store.messages.count) {
                    withAnimation(.smooth) {
                        proxy.scrollTo(store.messages.last?.id, anchor: .bottom)
                    }
                }
                .onChange(of: store.isTyping) { _, typing in
                    if typing {
                        withAnimation {
                            proxy.scrollTo("typing", anchor: .bottom)
                        }
                    }
                }
            }
            .navigationTitle("Assistant")
            .navigationBarTitleDisplayMode(.inline)
            .safeAreaInset(edge: .bottom) {
                inputBar
            }
            .background(Color(uiColor: .systemBackground))
        }
    }

    private var inputBar: some View {
        HStack(alignment: .bottom, spacing: 10) {
            TextField("Message", text: $store.draft, axis: .vertical)
                .lineLimit(1...5)
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 20))
                .focused($inputFocused)
                .onSubmit {
                    send()
                }
            Button {
                send()
            } label: {
                Image(systemName: "arrow.up.circle.fill")
                    .font(.system(size: 32))
                    .symbolRenderingMode(.hierarchical)
            }
            .disabled(store.draft.trimmingCharacters(in: .whitespaces).isEmpty || store.isTyping)
            .sensoryFeedback(.impact(weight: .light), trigger: store.messages.count)
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
    }

    private func send() {
        Task {
            await store.send()
        }
    }
}

private struct MessageBubble: View {
    let message: ChatMessage

    private var isUser: Bool {
        message.role == .user
    }

    var body: some View {
        HStack {
            if isUser {
                Spacer(minLength: 48)
            }
            VStack(alignment: isUser ? .trailing : .leading, spacing: 4) {
                Text(message.text)
                    .font(.body)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .foregroundStyle(isUser ? Color.white : Color.primary)
                    .background(
                        isUser ? Color.accentColor : Color(uiColor: .secondarySystemBackground),
                        in: RoundedRectangle(cornerRadius: 18)
                    )
                Text(message.sentAt, format: .dateTime.hour().minute())
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            if !isUser {
                Spacer(minLength: 48)
            }
        }
        .transition(
            .asymmetric(
                insertion: .move(edge: isUser ? .trailing : .leading).combined(with: .opacity),
                removal: .opacity
            )
        )
    }
}

private struct TypingIndicator: View {
    var body: some View {
        HStack(spacing: 5) {
            ForEach(0..<3, id: \.self) { index in
                Circle()
                    .fill(.secondary)
                    .frame(width: 8, height: 8)
                    .phaseAnimator([0.3, 1.0]) { content, phase in
                        content.opacity(phase)
                    } animation: { _ in
                        .easeInOut(duration: 0.5).delay(Double(index) * 0.15)
                    }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 18))
    }
}

#Preview {
    ChatScreen()
}

#Preview("Dark") {
    ChatScreen()
        .preferredColorScheme(.dark)
}
