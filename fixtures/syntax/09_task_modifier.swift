struct V: View {
    @State private var items: [String] = []
    var body: some View {
        List(items, id: \.self) { Text($0) }
            .task { items = await load() }
            .refreshable { await reload() }
    }
}
