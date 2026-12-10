import SwiftUI

// A screen captured in the middle of an edit: several syntax errors, healthy parts around them.

struct HalfTypedView: View {
    @State private var name = ""
    @State private var count = 0

    var body: some View {
        VStack(spacing: 16) {
            Text("Hello, \(name.isEmpty ? "stranger" : name)!")
                .font(.title)

            TextField("Your name", text: $name)
                .textFieldStyle(.roundedBorder)

            Button("Count: \(count)") {
                count +=
            }

            HStack {
                Image(systemName: "star.fill"
                Text("Unclosed call above")
            }

            Text("After the errors")
                .foregroundStyle(.
        }
        .padding()
    }
}

struct StillHealthyView: View {
    var body: some View {
        Label("This view is untouched", systemImage: "checkmark.circle")
    }
}

#Preview {
    HalfTypedView()
}
