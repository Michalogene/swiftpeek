import SwiftUI

/// Stage 20a: what a view without a height of its own gets in a row that is offered none (in a
/// scroll view): the height of the row, the minimum height of a frame, or 10 points.

/// Rows of a vertical stack, a lazy one, and rows aligned on a baseline.
struct RowFillView: View {
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Rectangle().fill(.red).frame(width: 6)
                        .accessibilityIdentifier("line")
                    Color.gray.frame(width: 100, height: 30)
                }
                .accessibilityIdentifier("row")
                LazyVStack(alignment: .leading) {
                    HStack {
                        Rectangle().fill(.green).frame(width: 6)
                            .accessibilityIdentifier("lazy-line")
                        Color.gray.frame(width: 100, height: 30)
                    }
                    .accessibilityIdentifier("lazy-row")
                }
                HStack(alignment: .firstTextBaseline) {
                    Rectangle().fill(.blue).frame(width: 6)
                        .accessibilityIdentifier("baseline-line")
                    Color.gray.frame(width: 100, height: 30)
                }
                .accessibilityIdentifier("baseline-row")
                HStack(alignment: .top) {
                    VStack(spacing: 4) {
                        Color.blue
                            .accessibilityIdentifier("nested-fill")
                        Color.gray.frame(width: 10, height: 20)
                    }
                    .accessibilityIdentifier("nested")
                    Color.gray.frame(width: 100, height: 70)
                }
                .accessibilityIdentifier("nested-row")
                HStack {
                    Rectangle().fill(.pink).frame(width: 6)
                        .accessibilityIdentifier("aspect-line")
                    Circle().aspectRatio(1, contentMode: .fit)
                        .accessibilityIdentifier("circle")
                    Color.gray.frame(width: 100, height: 40)
                }
                .accessibilityIdentifier("circle-row")
            }
        }
    }
}

/// Frames with a minimum, a maximum and an ideal height.
struct RowFrameFillView: View {
    private var line: some View {
        Rectangle().fill(.orange).frame(width: 6)
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    line.accessibilityIdentifier("min-line")
                    Color.gray.frame(width: 100, height: 20)
                }
                .frame(minHeight: 40)
                .accessibilityIdentifier("min")
                HStack {
                    line.accessibilityIdentifier("low-line")
                    Color.gray.frame(width: 100, height: 60)
                }
                .frame(minHeight: 40)
                .accessibilityIdentifier("low")
                HStack {
                    line.accessibilityIdentifier("max-line")
                    Color.gray.frame(width: 100, height: 20)
                }
                .frame(maxHeight: 50)
                .accessibilityIdentifier("max")
                HStack {
                    line.accessibilityIdentifier("ideal-line")
                    Color.gray.frame(width: 100, height: 20)
                }
                .frame(idealHeight: 45)
                .accessibilityIdentifier("ideal")
                ZStack {
                    line.accessibilityIdentifier("z-line")
                    Color.gray.frame(width: 30, height: 30)
                }
                .accessibilityIdentifier("z")
                Color.purple.frame(width: 20)
                    .accessibilityIdentifier("bare")
            }
        }
    }
}

/// The same across a horizontal scroll view.
struct ColumnFillView: View {
    var body: some View {
        ScrollView(.horizontal) {
            HStack(alignment: .top, spacing: 8) {
                VStack {
                    Rectangle().fill(.red).frame(height: 6)
                        .accessibilityIdentifier("bar")
                    Color.gray.frame(width: 80, height: 30)
                }
                .accessibilityIdentifier("column")
                VStack {
                    Rectangle().fill(.green).frame(height: 6)
                        .accessibilityIdentifier("wide-bar")
                    Color.gray.frame(width: 40, height: 30)
                }
                .frame(minWidth: 90)
                .accessibilityIdentifier("wide-column")
            }
        }
        .frame(height: 100)
    }
}

#Preview("Rows") {
    RowFillView()
}

#Preview("Frames") {
    RowFrameFillView()
}

#Preview("Columns") {
    ColumnFillView()
}
