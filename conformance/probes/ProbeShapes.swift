import SwiftUI

/// Shapes in rows of a scroll view, shape chains and boolean operations, meshes.
struct ProbeShapes: View {
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(0..<3) { i in
                    HStack(spacing: 12) {
                        ZStack {
                            Rectangle().fill(.blue).frame(width: 6)
                            Circle().fill(.white).stroke(.blue, lineWidth: i == 1 ? 4 : 2)
                                .frame(width: 18, height: 18)
                        }
                        .frame(width: 30)
                        VStack(alignment: .leading) {
                            Text("Stop \(i)")
                            Text("platform").font(.caption)
                        }
                        .padding(.vertical, 8)
                        Spacer()
                        Text("12:0\(i)")
                    }
                    .frame(minHeight: 60)
                }
                HStack {
                    Rectangle().fill(.red).frame(width: 6)
                    Text("no frame around")
                }
                HStack {
                    Rectangle().subtracting(Circle().size(width: 20, height: 20)).fill(.green)
                        .frame(width: 80, height: 40)
                    Circle().fill(.yellow).stroke(.black).frame(width: 40, height: 40)
                    Circle().stroke(.black, lineWidth: 6).fill(.yellow).frame(width: 40, height: 40)
                }
                MeshGradient(
                    width: 3, height: 3,
                    points: [
                        [0, 0], [0.5, 0], [1, 0],
                        [0, 0.5], [0.7, 0.4], [1, 0.5],
                        [0, 1], [0.5, 1], [1, 1],
                    ],
                    colors: [
                        .black, .purple, .black,
                        .indigo, .orange, .pink,
                        .black, .blue, .black,
                    ]
                )
                .frame(height: 220)
            }
            .padding()
        }
    }
}

#Preview {
    ProbeShapes()
}
