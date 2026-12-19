import SwiftUI
import PhotosUI

struct ProfileFields: Equatable {
    var firstName = "Maya"
    var lastName = "Lindqvist"
    var username = "maya.l"
    var email = "maya@example.com"
    var website = ""
    var bio = "Product designer. Coffee first."

    var firstNameError: String? {
        firstName.trimmingCharacters(in: .whitespaces).isEmpty ? "First name is required." : nil
    }

    var lastNameError: String? {
        lastName.trimmingCharacters(in: .whitespaces).isEmpty ? "Last name is required." : nil
    }

    var usernameError: String? {
        username.lowercased().wholeMatch(of: /[a-z0-9._]{3,20}/) == nil
            ? "Use 3 to 20 letters, numbers, dots or underscores."
            : nil
    }

    var emailError: String? {
        email.wholeMatch(of: /[^@\s]+@[^@\s]+\.[^@\s]+/) == nil ? "Enter a valid email address." : nil
    }

    var websiteError: String? {
        guard !website.isEmpty else { return nil }
        guard let url = URL(string: website), url.scheme == "https", url.host != nil else {
            return "Use a full https:// address."
        }
        return nil
    }

    var bioError: String? {
        bio.count > 160 ? "Keep your bio under 160 characters." : nil
    }

    var isValid: Bool {
        [firstNameError, lastNameError, usernameError, emailError, websiteError, bioError]
            .allSatisfy { $0 == nil }
    }
}

struct ProfileEditor: View {
    enum Field: Hashable, CaseIterable {
        case firstName, lastName, username, email, website, bio
    }

    @Environment(\.dismiss) private var dismiss
    @State private var fields = ProfileFields()
    @State private var avatar: Image?
    @State private var photoItem: PhotosPickerItem?
    @State private var showErrors = false
    @State private var isSaving = false
    @FocusState private var focus: Field?

    private var isDirty: Bool {
        fields != ProfileFields()
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    avatarHeader
                }
                .listRowBackground(Color.clear)
                Section("Name") {
                    TextField("First name", text: $fields.firstName)
                        .textContentType(.givenName)
                        .focused($focus, equals: .firstName)
                        .submitLabel(.next)
                        .onSubmit { move(from: .firstName) }
                    fieldError(fields.firstNameError)
                    TextField("Last name", text: $fields.lastName)
                        .textContentType(.familyName)
                        .focused($focus, equals: .lastName)
                        .submitLabel(.next)
                        .onSubmit { move(from: .lastName) }
                    fieldError(fields.lastNameError)
                }
                Section {
                    TextField("Username", text: $fields.username)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .focused($focus, equals: .username)
                        .submitLabel(.next)
                        .onSubmit { move(from: .username) }
                    fieldError(fields.usernameError)
                    TextField("Email", text: $fields.email)
                        .textContentType(.emailAddress)
                        .keyboardType(.emailAddress)
                        .textInputAutocapitalization(.never)
                        .focused($focus, equals: .email)
                        .submitLabel(.next)
                        .onSubmit { move(from: .email) }
                    fieldError(fields.emailError)
                } header: {
                    Text("Account")
                } footer: {
                    Text("Your email is never shown publicly.")
                }
                Section("Profile") {
                    TextField("Website", text: $fields.website)
                        .keyboardType(.URL)
                        .textContentType(.URL)
                        .textInputAutocapitalization(.never)
                        .focused($focus, equals: .website)
                        .submitLabel(.next)
                        .onSubmit { move(from: .website) }
                    fieldError(fields.websiteError)
                    TextField("Bio", text: $fields.bio, axis: .vertical)
                        .lineLimit(3...6)
                        .focused($focus, equals: .bio)
                        .submitLabel(.done)
                    HStack {
                        fieldError(fields.bioError)
                        Spacer()
                        Text("\(fields.bio.count)/160")
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .animation(.smooth, value: showErrors)
            .navigationTitle("Edit Profile")
            .navigationBarTitleDisplayMode(.inline)
            .interactiveDismissDisabled(isDirty && !isSaving)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") {
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(action: save) {
                        if isSaving {
                            ProgressView()
                        } else {
                            Text("Save")
                        }
                    }
                    .disabled(isSaving)
                }
            }
        }
    }

    private var avatarHeader: some View {
        VStack(spacing: 12) {
            Group {
                if let avatar {
                    avatar
                        .resizable()
                        .scaledToFill()
                } else {
                    Image(systemName: "person.crop.circle.fill")
                        .resizable()
                        .foregroundStyle(.tertiary)
                }
            }
            .frame(width: 104, height: 104)
            .clipShape(Circle())
            PhotosPicker(selection: $photoItem, matching: .images) {
                Label("Change photo", systemImage: "photo.on.rectangle")
            }
        }
        .frame(maxWidth: .infinity)
        .onChange(of: photoItem) { _, newItem in
            Task {
                await loadPhoto(newItem)
            }
        }
    }

    @ViewBuilder
    private func fieldError(_ message: String?) -> some View {
        if showErrors, let message {
            Label(message, systemImage: "exclamationmark.circle.fill")
                .font(.caption)
                .foregroundStyle(.red)
                .transition(.opacity.combined(with: .move(edge: .top)))
        }
    }

    private func loadPhoto(_ item: PhotosPickerItem?) async {
        guard let item,
              let data = try? await item.loadTransferable(type: Data.self),
              let uiImage = UIImage(data: data) else { return }
        avatar = Image(uiImage: uiImage)
    }

    private func move(from field: Field) {
        let all = Field.allCases
        guard let index = all.firstIndex(of: field), index + 1 < all.count else {
            focus = nil
            return
        }
        focus = all[index + 1]
    }

    private var firstInvalidField: Field {
        if fields.firstNameError != nil { return .firstName }
        if fields.lastNameError != nil { return .lastName }
        if fields.usernameError != nil { return .username }
        if fields.emailError != nil { return .email }
        if fields.websiteError != nil { return .website }
        return .bio
    }

    private func save() {
        showErrors = true
        guard fields.isValid else {
            focus = firstInvalidField
            return
        }
        isSaving = true
        Task {
            try? await Task.sleep(for: .seconds(1))
            isSaving = false
            dismiss()
        }
    }
}

#Preview {
    ProfileEditor()
}

#Preview("Dark") {
    ProfileEditor()
        .preferredColorScheme(.dark)
}
