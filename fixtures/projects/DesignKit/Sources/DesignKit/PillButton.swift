import SwiftUI

/// A capsule button label in the package's own `pill` color.
public struct PillButton: View {
    let title: String

    public init(title: String) {
        self.title = title
    }

    public var body: some View {
        Text(title)
            .font(.subheadline.weight(.semibold))
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .foregroundStyle(.white)
            .background(Capsule().fill(Color("pill", bundle: .module)))
    }
}

#Preview {
    PillButton(title: "Preview")
}
