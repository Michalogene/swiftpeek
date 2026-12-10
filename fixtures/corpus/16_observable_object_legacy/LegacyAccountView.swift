import SwiftUI
import Combine

final class AccountViewModel: ObservableObject {
    @Published var displayName = "Morgan"
    @Published var email = "morgan@example.com"
    @Published var marketingOptIn = false
    @Published private(set) var saveCount = 0

    var isValid: Bool {
        !displayName.isEmpty && email.contains("@")
    }

    func save() {
        guard isValid else { return }
        saveCount += 1
    }
}

final class SessionStore: ObservableObject {
    @Published var isSignedIn = true
}

struct LegacyAccountView: View {
    @StateObject private var model = AccountViewModel()
    @EnvironmentObject var session: SessionStore

    var body: some View {
        NavigationView {
            Form {
                Section(header: Text("Profile")) {
                    TextField("Display name", text: $model.displayName)
                    TextField("Email", text: $model.email)
                }
                Section(footer: Text("Saved \(model.saveCount) time(s).")) {
                    Toggle(isOn: $model.marketingOptIn) {
                        Text("Product news by email")
                    }
                }
                Section {
                    Button("Save", action: model.save)
                        .disabled(!model.isValid)
                    Button("Sign Out") {
                        session.isSignedIn = false
                    }
                    .foregroundColor(.red)
                }
                if !session.isSignedIn {
                    Text("Signed out")
                        .foregroundColor(.secondary)
                }
            }
            .navigationBarTitle("Account")
        }
        .navigationViewStyle(StackNavigationViewStyle())
    }
}

struct LegacyAccountView_Previews: PreviewProvider {
    static var previews: some View {
        Group {
            LegacyAccountView()
                .environmentObject(SessionStore())
            LegacyAccountView()
                .environmentObject(SessionStore())
                .preferredColorScheme(.dark)
                .previewDisplayName("Dark")
        }
    }
}
