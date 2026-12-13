import SwiftUI

struct SignUpView: View {
    @State private var name = ""
    @State private var email = ""
    @State private var password = ""
    @State private var acceptsTerms = false
    @State private var submitted = false

    private var emailIsValid: Bool {
        email.contains("@") && email.contains(".") && !email.hasPrefix("@")
    }

    private var passwordProblems: [String] {
        var problems: [String] = []
        if password.count < 8 { problems.append("At least 8 characters") }
        if !password.contains(where: { $0.isNumber }) { problems.append("At least one digit") }
        if password.lowercased() == password { problems.append("At least one capital letter") }
        return problems
    }

    private var canSubmit: Bool {
        !name.trimmingCharacters(in: .whitespaces).isEmpty
            && emailIsValid
            && passwordProblems.isEmpty
            && acceptsTerms
    }

    var body: some View {
        NavigationStack {
            Form {
                Section("Profile") {
                    TextField("Full name", text: $name)
                        .textContentType(.name)
                    TextField("Email", text: $email)
                        .keyboardType(.emailAddress)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }

                Section {
                    SecureField("Password", text: $password)
                } header: {
                    Text("Security")
                } footer: {
                    if password.isEmpty {
                        Text("Use 8 or more characters with a digit and a capital letter.")
                    } else if passwordProblems.isEmpty {
                        Label("Strong password", systemImage: "checkmark.shield")
                            .foregroundStyle(.green)
                    } else {
                        VStack(alignment: .leading, spacing: 2) {
                            ForEach(passwordProblems, id: \.self) { problem in
                                Text("• \(problem)")
                            }
                        }
                        .foregroundStyle(.red)
                    }
                }

                Section {
                    Toggle("I accept the terms of service", isOn: $acceptsTerms)
                }

                Section {
                    Button("Create Account") {
                        submitted = true
                    }
                    .frame(maxWidth: .infinity)
                    .disabled(!canSubmit)
                }

                if submitted {
                    Section {
                        Text("Welcome, \(name)!")
                            .font(.headline)
                    }
                }
            }
            .navigationTitle("Sign Up")
        }
    }
}

#Preview {
    SignUpView()
}
