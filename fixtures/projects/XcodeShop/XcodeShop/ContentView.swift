import SwiftUI
import DesignKit

/// The app's screen: a model from the Shared group (outside the app folder), a loose JPEG of
/// the Resources build phase, a color of the app catalog and a view of the local DesignKit
/// package (a product dependency of the target).
struct ContentView: View {
    let store = Store.demo

    var body: some View {
        VStack(spacing: 12) {
            Image("hero")
                .resizable()
                .frame(width: 160, height: 90)
            Text(store.title)
                .font(.title2.bold())
                .foregroundStyle(Color("brand"))
            Text("\(store.items) items")
            PillButton(title: "Shop now")
        }
        .padding()
    }
}

#Preview {
    ContentView()
}
