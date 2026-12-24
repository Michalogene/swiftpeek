import Charts
import SwiftUI

/// Emoji, Chinese, Japanese and Korean everywhere text can be (ADR-0036).
struct LanguagesView: View {
    @State private var name = "さくら 🌸"
    @State private var likes = 3

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Text("Hello 👋 こんにちは 你好 안녕하세요")
                        .font(.headline)
                    Text("👍🏽 👨‍👩‍👧‍👦 🏳️‍🌈 ❤️‍🔥 1️⃣ 🇫🇷 🇯🇵 🇰🇷 🏴󠁧󠁢󠁳󠁣󠁴󠁿 ⭐️ ✅ ⚠️")
                        .font(.title2)
                    Text("日本語の文章は、単語の間に空白がありません。「かぎ括弧」や句読点は、行の先頭に来ません。")
                    Text("中文的句子也没有空格，所以可以在任何两个字之间换行，但是标点不能放在行首。")
                    Text("한국어는 낱말 사이에서만 줄을 바꿉니다. 미리보기도 그렇게 합니다.")
                        .fontWeight(.bold)
                    HStack {
                        Text("直").environment(\.locale, Locale(identifier: "ja"))
                        Text("直").environment(\.locale, Locale(identifier: "zh-Hans"))
                        Text("直").environment(\.locale, Locale(identifier: "zh-Hant"))
                        Text("直").environment(\.locale, Locale(identifier: "ko"))
                        Text("😀 secondary").foregroundStyle(.secondary)
                    }
                    .font(.title)
                    TextField("名前", text: $name)
                        .textFieldStyle(.roundedBorder)
                    Button("いいね ❤️ \(likes)") { likes += 1 }
                        .buttonStyle(.borderedProminent)
                    Chart {
                        BarMark(x: .value("City", "東京 🗼"), y: .value("Trips", 5))
                        BarMark(x: .value("City", "北京"), y: .value("Trips", 3))
                        BarMark(x: .value("City", "서울"), y: .value("Trips", 4))
                    }
                    .frame(height: 130)
                }
                .padding()
            }
            .navigationTitle("世界 🌏")
        }
    }
}

#Preview {
    LanguagesView()
}
