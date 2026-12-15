import SwiftUI

struct AnimatedSettingsView: View {
    enum Plan: String, CaseIterable, Identifiable {
        case free = "Free", plus = "Plus", pro = "Pro"
        var id: String { rawValue }
    }

    @Namespace private var selection
    @State private var plan: Plan = .plus
    @State private var showDetails = true
    @State private var notifications = 3
    @State private var syncing = false

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    HStack(spacing: 0) {
                        ForEach(Plan.allCases) { item in
                            Text(item.rawValue)
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(plan == item ? .white : .primary)
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 10)
                                .background {
                                    if plan == item {
                                        Capsule()
                                            .fill(.blue)
                                            .matchedGeometryEffect(id: "pill", in: selection)
                                    }
                                }
                                .contentShape(Capsule())
                                .onTapGesture {
                                    withAnimation(.spring(response: 0.35, dampingFraction: 0.8)) {
                                        plan = item
                                    }
                                }
                                .accessibilityIdentifier("plan-\(item.rawValue)")
                        }
                    }
                    .padding(4)
                    .background(Color.gray.opacity(0.15), in: Capsule())

                    Button {
                        withAnimation(.easeInOut(duration: 0.25)) { showDetails.toggle() }
                    } label: {
                        Label(showDetails ? "Hide details" : "Show details",
                              systemImage: "chevron.down")
                    }
                    .accessibilityIdentifier("details")

                    if showDetails {
                        Text("\(plan.rawValue) includes \(plan == .free ? 1 : plan == .plus ? 5 : 20) devices.")
                            .transition(.move(edge: .top).combined(with: .opacity))
                            .accessibilityIdentifier("summary")
                    }

                    HStack {
                        Image(systemName: "bell.fill")
                            .symbolEffect(.bounce, value: notifications)
                        Text("\(notifications) new")
                            .contentTransition(.numericText())
                            .animation(.snappy, value: notifications)
                        Spacer()
                        Button("Add") { notifications += 1 }
                            .buttonStyle(.bordered)
                            .accessibilityIdentifier("add")
                    }

                    HStack {
                        Image(systemName: "arrow.triangle.2.circlepath")
                            .rotationEffect(.degrees(syncing ? 360 : 0))
                            .animation(.linear(duration: 1).repeatForever(autoreverses: false), value: syncing)
                        Text(syncing ? "Syncing…" : "Up to date")
                        Spacer()
                        Toggle("Sync", isOn: $syncing).labelsHidden()
                    }

                    Text("NEW")
                        .font(.caption.bold())
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(.pink, in: Capsule())
                        .foregroundStyle(.white)
                        .phaseAnimator([1.0, 1.2]) { content, scale in
                            content.scaleEffect(scale)
                        }
                }
                .padding()
            }
            .navigationTitle("Plan")
        }
    }
}

#Preview {
    AnimatedSettingsView()
}
