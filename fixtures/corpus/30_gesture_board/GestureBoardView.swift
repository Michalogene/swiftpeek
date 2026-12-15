import SwiftUI

struct Sticker: Identifiable {
    let id: Int
    var symbol: String
    var favorite = false
}

struct GestureBoardView: View {
    @State private var stickers = [
        Sticker(id: 1, symbol: "leaf.fill"),
        Sticker(id: 2, symbol: "sun.max.fill"),
        Sticker(id: 3, symbol: "star.fill"),
    ]
    @State private var cardOffset: CGSize = .zero
    @State private var status = "Drag the card or tap a sticker"
    @GestureState private var isDragging = false
    @State private var pressing = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 24) {
                RoundedRectangle(cornerRadius: 20)
                    .fill(isDragging ? Color.orange : Color.indigo)
                    .frame(width: 220, height: 140)
                    .overlay {
                        Text(isDragging ? "Moving…" : "Drag me")
                            .font(.title2.bold())
                            .foregroundStyle(.white)
                    }
                    .offset(cardOffset)
                    .gesture(
                        DragGesture()
                            .updating($isDragging) { _, state, _ in state = true }
                            .onChanged { value in cardOffset = value.translation }
                            .onEnded { value in
                                if abs(value.translation.width) > 100 {
                                    status = value.translation.width > 0 ? "Swiped right" : "Swiped left"
                                } else {
                                    status = "Dropped at \(Int(value.translation.width)), \(Int(value.translation.height))"
                                }
                                cardOffset = .zero
                            }
                    )
                    .accessibilityIdentifier("card")

                HStack(spacing: 16) {
                    ForEach($stickers) { $sticker in
                        Image(systemName: sticker.symbol)
                            .font(.system(size: 32))
                            .foregroundStyle(.green)
                            .frame(width: 72, height: 72)
                            .background(sticker.favorite ? Color.yellow.opacity(0.4) : Color.gray.opacity(0.15),
                                        in: RoundedRectangle(cornerRadius: 16))
                            .onTapGesture(count: 2) {
                                sticker.favorite.toggle()
                                status = sticker.favorite ? "Favorited \(sticker.symbol)" : "Unfavorited \(sticker.symbol)"
                            }
                            .onLongPressGesture(minimumDuration: 0.8) {
                                stickers.removeAll { $0.id == sticker.id }
                                status = "Removed a sticker"
                            } onPressingChanged: { isPressing in
                                pressing = isPressing
                            }
                            .accessibilityIdentifier("sticker-\(sticker.id)")
                    }
                }

                Text(status)
                    .font(.callout)
                    .foregroundStyle(pressing ? .red : .secondary)
                    .accessibilityIdentifier("status")

                Spacer()
            }
            .padding(.top, 32)
            .navigationTitle("Board")
        }
    }
}

#Preview {
    GestureBoardView()
}
