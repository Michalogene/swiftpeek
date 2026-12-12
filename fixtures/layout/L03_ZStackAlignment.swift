import SwiftUI

struct ZStackAlignmentView: View {
    var body: some View {
        VStack(spacing: 32) {
            ZStack(alignment: .bottomTrailing) {
                Rectangle()
                    .fill(Color.indigo)
                    .frame(width: 200, height: 140)
                Circle()
                    .fill(Color.yellow)
                    .frame(width: 50, height: 50)
            }

            ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: 12)
                    .fill(Color.teal)
                    .frame(width: 200, height: 100)
                Text("Top leading")
                    .foregroundStyle(.white)
                    .padding(8)
            }

            ZStack {
                Circle().fill(Color.pink).frame(width: 120, height: 120)
                Text("Center").font(.headline).foregroundColor(.white)
            }
        }
    }
}

#Preview {
    ZStackAlignmentView()
}
