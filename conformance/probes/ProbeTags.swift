import SwiftUI

private struct Crop: Identifiable, Hashable {
    let id: Int
    let name: String
}

/// What a picker finds when its options come from a `ForEach` and have no `.tag`.
struct ProbeTags: View {
    private let beds = ["North", "South", "East"]
    private let crops = [Crop(id: 1, name: "Basil"), Crop(id: 2, name: "Leek"), Crop(id: 3, name: "Kale")]
    @State private var two = 2
    @State private var three = 3
    @State private var bed = "South"
    @State private var optional: String? = "South"
    @State private var whole = Crop(id: 2, name: "Leek")
    @State private var ten = 20

    var body: some View {
        Form {
            Picker("Range 2..<9 at 2", selection: $two) { ForEach(2..<9) { Text("value \($0)") } }
            Picker("Same, id self", selection: $two) { ForEach(2..<9, id: \.self) { Text("value \($0)") } }
            Picker("Range 0..<9 at 3", selection: $three) { ForEach(0..<9) { Text("value \($0)") } }
            Picker("Strings", selection: $bed) { ForEach(beds, id: \.self) { Text($0) } }
            Picker("Identifiable", selection: $two) { ForEach(crops) { Text($0.name) } }
            Picker("Optional", selection: $optional) { ForEach(beds, id: \.self) { Text($0) } }
            Picker("Whole", selection: $whole) { ForEach(crops) { Text($0.name) } }
            Picker("Section", selection: $bed) { Section("S") { ForEach(beds, id: \.self) { Text($0) } } }
            Picker("Tagged range", selection: $ten) { ForEach(1..<4) { Text("value \($0)").tag($0 * 10) } }
            Picker("Offsets", selection: $two) {
                ForEach(Array(beds.enumerated()), id: \.offset) { Text($0.element) }
            }
            Picker("Segments", selection: $two) { ForEach(2..<6) { Text("v\($0)") } }
                .pickerStyle(.segmented)
        }
    }
}

#Preview {
    ProbeTags()
}
