import SwiftUI
import PhotosUI

/// Stage 19b: the resting state of what a finger moves — drag and drop, scroll views that stop
/// at views, programmatic positions — and the photo picker, haptics and symbol effects.

private struct Tile: View {
    let index: Int

    var body: some View {
        RoundedRectangle(cornerRadius: 12)
            .fill(Color(hue: Double(index) / 8, saturation: 0.6, brightness: 0.9))
            .frame(width: 200, height: 70)
    }
}

/// Carousels: `viewAligned`, and positions given by a binding.
struct CarouselsView: View {
    @State private var none: Int?
    @State private var third: Int? = 3
    @State private var led: Int? = 3
    @State private var centred: Int? = 3
    @State private var edge = ScrollPosition(edge: .trailing)

    var body: some View {
        VStack(spacing: 14) {
            carousel("rest")
                .scrollPosition(id: $none)
            carousel("nearest")
                .scrollPosition(id: $third)
            carousel("leading")
                .scrollPosition(id: $led, anchor: .leading)
            carousel("centre")
                .scrollPosition(id: $centred, anchor: .center)
            carousel("edge")
                .scrollPosition($edge)
        }
    }

    private func carousel(_ name: String) -> some View {
        ScrollView(.horizontal) {
            HStack(spacing: 12) {
                ForEach(0..<8) { i in
                    Tile(index: i)
                        .accessibilityIdentifier("\(name)-\(i)")
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.viewAligned)
        .contentMargins(.horizontal, 20, for: .scrollContent)
        .accessibilityIdentifier(name)
    }
}

/// `ScrollViewReader`: the content scrolled when the view appears.
struct ScrolledListView: View {
    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(spacing: 8) {
                    ForEach(0..<40) { i in
                        Text("Row \(i)")
                            .frame(maxWidth: .infinity)
                            .frame(height: 36)
                            .background(.quaternary, in: .rect(cornerRadius: 8))
                            .accessibilityIdentifier("row-\(i)")
                    }
                }
                .padding(.horizontal)
            }
            .accessibilityIdentifier("list")
            .onAppear { proxy.scrollTo(20, anchor: .center) }
        }
    }
}

/// Cards to drag, places to drop them, and the photo picker.
struct DropsView: View {
    @State private var photo: PhotosPickerItem?
    @State private var photos: [PhotosPickerItem] = []
    @State private var dropped = "Nothing dropped"
    @State private var isTargeted = false
    @State private var taps = 0

    var body: some View {
        VStack(spacing: 16) {
            HStack(spacing: 12) {
                Text("Word")
                    .frame(width: 90, height: 50)
                    .background(.yellow, in: .rect(cornerRadius: 10))
                    .draggable("Word")
                    .accessibilityIdentifier("draggable")
                Text("Provider")
                    .frame(width: 90, height: 50)
                    .background(.mint, in: .rect(cornerRadius: 10))
                    .onDrag { NSItemProvider(object: "Provider" as NSString) }
                    .accessibilityIdentifier("on-drag")
                Text("Preview")
                    .frame(width: 90, height: 50)
                    .background(.pink.opacity(0.5), in: .rect(cornerRadius: 10))
                    .draggable("Preview") {
                        Text("Preview").padding().background(.thinMaterial)
                    }
                    .accessibilityIdentifier("with-preview")
            }
            Text(dropped)
                .frame(maxWidth: .infinity)
                .frame(height: 80)
                .background(isTargeted ? Color.green.opacity(0.3) : Color.gray.opacity(0.2), in: .rect(cornerRadius: 14))
                .dropDestination(for: String.self) { items, _ in
                    dropped = items.joined(separator: ", ")
                    return true
                } isTargeted: { isTargeted = $0 }
                .accessibilityIdentifier("drop")
            PhotosPicker("Choose a photo", selection: $photo, matching: .images)
                .accessibilityIdentifier("picker")
            PhotosPicker(selection: $photos, maxSelectionCount: 3, matching: .any(of: [.images, .videos])) {
                Label("Add photos", systemImage: "photo.on.rectangle")
            }
            .buttonStyle(.borderedProminent)
            .accessibilityIdentifier("picker-label")
            Button {
                taps += 1
            } label: {
                Image(systemName: "heart.fill")
                    .font(.largeTitle)
                    .symbolEffect(.bounce.up.byLayer, options: .speed(2).repeat(2), value: taps)
                    .symbolEffect(.pulse, isActive: taps > 100)
                    .contentTransition(.symbolEffect(.replace.downUp))
            }
            .sensoryFeedback(.impact(weight: .heavy, intensity: 0.7), trigger: taps)
            .sensoryFeedback(.success, trigger: taps) { _, new in new > 3 }
            .accessibilityIdentifier("heart")
        }
        .padding()
    }
}

#Preview("carousels") { CarouselsView() }
#Preview("list") { ScrolledListView() }
#Preview("drops") { DropsView() }
