import SwiftUI

struct Message: Identifiable, Equatable {
    let id: Int
    let text: String
    let isMine: Bool
}

struct ChatView: View {
    @State private var messages: [Message] = [
        Message(id: 1, text: "Hey! Are we still on for Saturday?", isMine: false),
        Message(id: 2, text: "Yes! 10am at the trailhead?", isMine: true),
        Message(id: 3, text: "Perfect. I'll bring snacks 🥨", isMine: false),
        Message(id: 4, text: "Great, I'll bring the map and some water for both of us.", isMine: true),
    ]
    @State private var draft = ""

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(spacing: 8) {
                        ForEach(messages) { message in
                            MessageBubble(message: message)
                                .id(message.id)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                }
                .onChange(of: messages) {
                    if let last = messages.last {
                        proxy.scrollTo(last.id, anchor: .bottom)
                    }
                }
            }
            .safeAreaInset(edge: .bottom) {
                HStack(spacing: 8) {
                    TextField("Message", text: $draft, axis: .vertical)
                        .lineLimit(1...4)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .overlay(Capsule().stroke(.quaternary))
                    Button {
                        send()
                    } label: {
                        Image(systemName: "arrow.up.circle.fill")
                            .font(.system(size: 30))
                    }
                    .disabled(draft.isEmpty)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(.bar)
            }
            .navigationTitle("Sam")
            .navigationBarTitleDisplayMode(.inline)
        }
    }

    private func send() {
        let id = (messages.map(\.id).max() ?? 0) + 1
        messages.append(Message(id: id, text: draft, isMine: true))
        draft = ""
    }
}

struct MessageBubble: View {
    let message: Message

    var body: some View {
        HStack {
            if message.isMine {
                Spacer(minLength: 60)
            }
            Text(message.text)
                .padding(.horizontal, 14)
                .padding(.vertical, 9)
                .foregroundStyle(message.isMine ? .white : .primary)
                .background(
                    message.isMine ? Color.blue : Color(.secondarySystemBackground),
                    in: RoundedRectangle(cornerRadius: 18, style: .continuous)
                )
            if !message.isMine {
                Spacer(minLength: 60)
            }
        }
    }
}

#Preview {
    ChatView()
}
