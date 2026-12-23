import SwiftUI

/// Which page a `TabView` opens on when its pages come from a `ForEach` and have no `.tag`.
struct ProbePages: View {
    private let beds = ["North", "South", "East"]
    @State private var bed = "South"
    @State private var two = 2
    @State private var same = 2
    @State private var optional: String? = "South"

    var body: some View {
        VStack(spacing: 12) {
            TabView(selection: $bed) { ForEach(beds, id: \.self) { Text("strings " + $0) } }
            TabView(selection: $two) { ForEach(1..<6) { Text("range value \($0)") } }
            TabView(selection: $same) { ForEach(1..<6, id: \.self) { Text("id self value \($0)") } }
            TabView(selection: $optional) { ForEach(beds, id: \.self) { Text("optional " + $0) } }
        }
        .tabViewStyle(.page)
    }
}

#Preview {
    ProbePages()
}
