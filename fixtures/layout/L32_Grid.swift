import SwiftUI

/// Stage 12: `Grid` and `GridRow` — columns as wide as their widest cell, spanning cells,
/// column alignment, unsized dividers, flexible cells.
struct GridFixtureView: View {
    var body: some View {
        VStack(spacing: 24) {
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 6) {
                GridRow {
                    Text("Name")
                        .font(.headline)
                        .accessibilityIdentifier("head-name")
                    Text("Qty")
                        .font(.headline)
                        .gridColumnAlignment(.trailing)
                        .accessibilityIdentifier("head-qty")
                    Text("Price")
                        .font(.headline)
                        .gridColumnAlignment(.trailing)
                        .accessibilityIdentifier("head-price")
                }
                Divider()
                    .gridCellUnsizedAxes(.horizontal)
                    .accessibilityIdentifier("divider")
                GridRow {
                    Text("Apples")
                        .accessibilityIdentifier("name-0")
                    Text("3")
                        .accessibilityIdentifier("qty-0")
                    Text("$1.20")
                        .accessibilityIdentifier("price-0")
                }
                GridRow {
                    Text("Watermelon")
                        .accessibilityIdentifier("name-1")
                    Text("12")
                        .accessibilityIdentifier("qty-1")
                    Text("$24.00")
                        .accessibilityIdentifier("price-1")
                }
                GridRow {
                    Text("Total")
                        .font(.headline)
                        .gridCellColumns(2)
                        .accessibilityIdentifier("total-label")
                    Text("$25.20")
                        .font(.headline)
                        .accessibilityIdentifier("total")
                }
            }
            .accessibilityIdentifier("table")

            Grid {
                GridRow {
                    Color.red
                        .accessibilityIdentifier("red")
                    Color.green
                        .frame(width: 60)
                        .accessibilityIdentifier("green")
                }
                GridRow(alignment: .top) {
                    Text("Top")
                        .accessibilityIdentifier("top-text")
                    Color.blue
                        .frame(height: 60)
                        .accessibilityIdentifier("blue")
                }
            }
            .frame(height: 160)
            .accessibilityIdentifier("colors")
        }
        .padding()
    }
}

#Preview {
    GridFixtureView()
}
