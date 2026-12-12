import SwiftUI

struct GradientsView: View {
    var body: some View {
        VStack(spacing: 16) {
            LinearGradient(colors: [.blue, .purple], startPoint: .leading, endPoint: .trailing)
                .frame(height: 100)
            LinearGradient(colors: [.orange, .red, .pink], startPoint: .top, endPoint: .bottom)
                .frame(height: 100)
                .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
            RadialGradient(colors: [.yellow, .orange], center: .center, startRadius: 0, endRadius: 80)
                .frame(width: 160, height: 160)
                .clipShape(Circle())
            Text("Gradient text")
                .font(.largeTitle.bold())
                .foregroundStyle(LinearGradient(colors: [.green, .blue], startPoint: .leading, endPoint: .trailing))
        }
        .padding()
    }
}

#Preview {
    GradientsView()
}
