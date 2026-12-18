import SwiftUI

// In the app folder but in no build phase: not part of any target, so not indexed with the
// app (otherwise `ContentView` would be declared twice).
struct ContentView: View {
    var body: some View { Text("Unlisted") }
}
