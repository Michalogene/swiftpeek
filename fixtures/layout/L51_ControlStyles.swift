import SwiftUI
struct CheckStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button { configuration.isOn.toggle() } label: {
            HStack { Image(systemName: configuration.isOn ? "checkmark.circle.fill" : "circle").foregroundStyle(configuration.isOn ? .green : .secondary); configuration.label }
        }.buttonStyle(.plain)
    }
}
struct RingStyle: ProgressViewStyle {
    func makeBody(configuration: Configuration) -> some View {
        ZStack {
            Circle().stroke(.quaternary, lineWidth: 6)
            Circle().trim(from: 0, to: configuration.fractionCompleted ?? 0).stroke(AngularGradient(colors: [.pink, .orange], center: .center), style: StrokeStyle(lineWidth: 6, lineCap: .round)).rotationEffect(.degrees(-90))
            configuration.currentValueLabel.font(.caption.bold())
        }.frame(width: 56, height: 56)
    }
}
struct VLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View { VStack { configuration.icon.font(.title2).foregroundStyle(.blue); configuration.title.font(.caption) } }
}
struct Card: GroupBoxStyle {
    func makeBody(configuration: Configuration) -> some View { VStack(alignment: .leading) { configuration.label.font(.headline); configuration.content }.padding().background(.yellow.opacity(0.2), in: .rect(cornerRadius: 16)) }
}
struct BigGauge: GaugeStyle { func makeBody(configuration: Configuration) -> some View { VStack { Text(configuration.value, format: .percent); ProgressView(value: configuration.value); configuration.label } } }
struct UField: TextFieldStyle { func _body(configuration: TextField<Self._Label>) -> some View { configuration.padding(10).background(.gray.opacity(0.2), in: .capsule) } }
struct VContent: LabeledContentStyle { func makeBody(configuration: Configuration) -> some View { VStack(alignment: .leading) { configuration.label.font(.caption); configuration.content.bold() } } }
struct DG: DisclosureGroupStyle { func makeBody(configuration: Configuration) -> some View { VStack { Button { withAnimation { configuration.isExpanded.toggle() } } label: { HStack { configuration.label; Spacer(); Text(configuration.isExpanded ? "Hide" : "Show") } }; if configuration.isExpanded { configuration.content } } } }
struct Red: ToggleStyle { func makeBody(configuration: Configuration) -> some View { Toggle(configuration).tint(.red) } }
/// Controls drawn by the styles of a project, open gauges, border shapes, gradients that turn.
struct ControlStyles: View {
    @State var on = true; @State var t = ""; @State var ex = true
    let columns: [GridItem] = Array(repeating: .init(.flexible(), spacing: 2), count: 4)
    var body: some View {
        VStack(spacing: 6) {
            Toggle("Milk", isOn: $on).toggleStyle(CheckStyle())
            Toggle("Red", isOn: $on).toggleStyle(Red())
            HStack {
              ProgressView(value: 0.7) { Text("x") } currentValueLabel: { Text("70%") }.progressViewStyle(RingStyle())
              Label("Home", systemImage: "house").labelStyle(VLabel())
              Divider().frame(height: 30)
              Gauge(value: 0.4) { Text("BPM") } currentValueLabel: { Text("72") }.gaugeStyle(.accessoryCircular).tint(.red)
              Gauge(value: 20, in: 0...40) { Text("T") } currentValueLabel: { Text("20") } minimumValueLabel: { Text("0") } maximumValueLabel: { Text("40") }.gaugeStyle(.accessoryCircular)
              Gauge(value: 0.4) { Text("BPM") } currentValueLabel: { Text("72") }.gaugeStyle(.accessoryCircularCapacity)
            }
            Gauge(value: 0.4) { Text("Big") }.gaugeStyle(BigGauge())
            GroupBox("Notes") { Text("Hello") }.groupBoxStyle(Card())
            LabeledContent("Name", value: "Ada").labeledContentStyle(VContent())
            TextField("Search", text: $t).textFieldStyle(UField())
            DisclosureGroup("More", isExpanded: $ex) { Text("inside") }.disclosureGroupStyle(DG())
            HStack {
              Button("", systemImage: "plus") {}.labelStyle(.iconOnly).buttonStyle(.borderedProminent).buttonBorderShape(.circle)
              Button { } label: { Image(systemName: "heart") }.buttonStyle(.bordered).buttonBorderShape(.circle)
              Button("Go") {}.buttonStyle(.bordered).buttonBorderShape(.roundedRectangle(radius: 2))
              Circle().trim(from: 0, to: 0.7).stroke(AngularGradient(stops: [.init(color: .red, location: 0), .init(color: .blue, location: 1)], center: .center), lineWidth: 6).rotationEffect(.degrees(-90)).frame(width: 44, height: 44)
              RoundedRectangle(cornerRadius: 12).fill(MeshGradient(width: 2, height: 2, points: [[0,0],[1,0],[0,1],[1,1]], colors: [.red, .blue, .green, .yellow])).frame(width: 60, height: 44)
            }
            LazyVGrid(columns: columns, spacing: 2) { ForEach(0..<4) { _ in Rectangle().fill(.radialGradient(stops: [.init(color: .white, location: 0), .init(color: .indigo, location: 1)], center: .center, startRadius: 0, endRadius: 30)).frame(height: 24) } }
        }.padding()
    }
}
#Preview { ControlStyles() }
