import Charts
import SwiftUI

/// Forms of common initializers that agents write and 0.4.1 did not know.
struct AgentHabits: View {
    @State private var text = ""
    @State private var size = "M"
    @State private var due = Date(timeIntervalSince1970: 1_750_000_000)

    var body: some View {
        VStack(spacing: 8) {
            TextField("Message", text: $text, prompt: Text("Ask anything").foregroundStyle(.red), axis: .vertical)
            Picker("Size", selection: $size) {
                ForEach(["S", "M", "L"], id: \.self, content: Text.init)
            }
            .pickerStyle(.segmented)
            DatePicker(selection: $due, displayedComponents: .date) {
                Label("Due", systemImage: "calendar")
            }
            Link("Site", destination: URL(string: "https://example.com")!)
            HStack {
                Text("one").padding(8).background(.background.secondary, in: .rect(cornerRadius: 8))
                Divider().frame(height: 24)
                Text("two").padding(8).background(.fill.tertiary, in: .rect(cornerRadius: 8))
                Divider().padding(.vertical, 4)
                Toggle("Power", isOn: .constant(true)).labelsHidden()
                Image(systemName: "gobackward.15").font(.title)
                Image(systemName: "goforward.30").font(.title)
            }
            .fixedSize(horizontal: false, vertical: true)
            Chart {
                ForEach([1, 3, 5], id: \.self) { x in
                    AreaMark(x: .value("x", x), y: .value("y", x + 2))
                        .foregroundStyle(.linearGradient(colors: [.green, .clear], startPoint: .top, endPoint: .bottom))
                }
                RectangleMark(xStart: .value("from", 2), xEnd: .value("to", 3))
                    .foregroundStyle(.red.opacity(0.2))
            }
            .frame(height: 100)
            Chart {
                RectangleMark(xStart: .value("from", 2), xEnd: .value("to", 5), y: .value("stage", "Deep"))
                    .clipShape(.capsule)
                RectangleMark(xStart: .value("from", 5), xEnd: .value("to", 9), y: .value("stage", "REM"))
                    .foregroundStyle(.pink)
                    .clipShape(RoundedRectangle(cornerRadius: 4))
            }
            .frame(height: 90)
        }
        .padding()
    }
}

#Preview { AgentHabits() }
