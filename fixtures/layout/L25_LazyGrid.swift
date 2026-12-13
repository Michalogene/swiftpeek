import SwiftUI

struct GridView: View {
    let columns = [GridItem(.adaptive(minimum: 80), spacing: 8)]
    let fixed = [GridItem(.fixed(60)), GridItem(.flexible()), GridItem(.flexible())]

    var body: some View {
        VStack(spacing: 20) {
            LazyVGrid(columns: columns, spacing: 8) {
                ForEach(0..<7) { i in
                    RoundedRectangle(cornerRadius: 8)
                        .fill(.blue.opacity(0.2 + Double(i) * 0.1))
                        .frame(height: 50)
                        .overlay(Text("\(i)"))
                        .accessibilityIdentifier("adaptive-\(i)")
                }
            }
            LazyVGrid(columns: fixed, alignment: .leading, spacing: 6) {
                ForEach(0..<6) { i in
                    Text("Cell \(i)")
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.green.opacity(0.2))
                        .accessibilityIdentifier("fixed-\(i)")
                }
            }
            ScrollView(.horizontal) {
                LazyHGrid(rows: [GridItem(.fixed(30)), GridItem(.fixed(30))], spacing: 10) {
                    ForEach(0..<10) { i in
                        Capsule().fill(.orange).frame(width: 60)
                    }
                }
            }
        }
        .padding()
    }
}

#Preview {
    GridView()
}
