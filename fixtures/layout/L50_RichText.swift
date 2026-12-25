import SwiftUI
/// Markdown in localized strings, `Text` in `Text`, attributed strings and inflection (ADR-0037).
struct RichText: View {
    let n = 12345; let d = 3.14
    let answer = "Use **bold** and `code`"
    let key: LocalizedStringKey = "A **key** in a `let`"
    var attr: AttributedString {
        var a = AttributedString("Read the terms of service")
        if let r = a.range(of: "terms of service") { a[r].foregroundColor = .orange; a[r].underlineStyle = .single; a[r].font = .headline }
        return a
    }
    var md: AttributedString { (try? AttributedString(markdown: "Parsed **bold** *it* [link](https://a.b)")) ?? AttributedString("no") }
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Hello **bold** and *italic*, `code`, ~~old~~ [a link](https://a.b).")
            Text("You have **\(n)** steps, \(d) km")
            Text(answer)
            Text(.init(answer))
            Text(LocalizedStringKey(answer))
            Text(key)
            Text(verbatim: "**raw**")
            Text("\(Text("54").font(.title2).bold()) \(Text("bpm").font(.caption).foregroundStyle(.secondary))")
            Text("June ").bold() + Text("2025").foregroundColor(.red) + Text(" x").font(.largeTitle)
            Text(attr)
            Text(md)
            Text("^[\(3) message](inflect: true)")
            Text("A long paragraph with **strong words in it** that wraps on *several lines* and goes on \(Text("BIG").font(.largeTitle)) then ends normally here.")
            Label("**Bold** label", systemImage: "star")
            Button("Tap **me** \(n)") {}
            Text("Under").underline(pattern: .dash, color: .red)
            Text("Hi \(Image(systemName: "star.fill")) **x**")
        }.padding()
    }
}
#Preview { RichText() }
