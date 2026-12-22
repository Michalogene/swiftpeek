import SwiftUI

/// Where do short last lines break, and which proposal do the children of stacks get?
struct ProbeWraps: View {
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 6) {
                ForEach([150.0, 200, 260, 320], id: \.self) { width in
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Select sky, subject or background in one tap")
                        Text("Welcome to Fieldmark").font(.title2.bold())
                        Text("A row with enough text to wrap onto a second line")
                    }
                    .frame(width: width, alignment: .leading)
                    .border(.red.opacity(0.4))
                }
                HStack {
                    Rectangle().fill(.red).frame(width: 6)
                    Text("in a VStack")
                }
                LazyVStack(alignment: .leading) {
                    HStack {
                        Rectangle().fill(.green).frame(width: 6)
                        Text("in a LazyVStack")
                    }
                }
                HStack {
                    VStack {
                        Color.blue
                        Text("a")
                    }
                    Text("three\nlines\nhere")
                }
                HStack {
                    Rectangle().fill(.orange).frame(width: 6)
                    Text("min height")
                }
                .frame(minHeight: 40)
                .border(.gray)
            }
        }
        .padding()
    }
}

#Preview {
    ProbeWraps()
}
