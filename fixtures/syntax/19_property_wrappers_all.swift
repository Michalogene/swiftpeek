struct S: View {
    @State var a = 0
    @Binding var b: Int
    @Environment(\.colorScheme) var scheme
    @Environment(Model.self) var model
    @Bindable var m: Model
    @FocusState var focused: Bool
    @AppStorage("k") var k = ""
    @SceneStorage("s") var s = ""
    @Namespace var ns
    @ScaledMetric(relativeTo: .body) var size = 20.0
    var body: some View { EmptyView() }
}
