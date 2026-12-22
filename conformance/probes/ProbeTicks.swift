import Charts
import SwiftUI

/// Which values does an automatic axis choose, by range and by height?
struct ProbeTicks: View {
    private let tops: [Double] = [
        0.8, 1, 1.5, 2, 3, 3.7, 4.3, 5, 6, 7, 8, 9, 10, 12, 15, 18, 22, 27, 35, 45, 60, 75, 90, 110,
    ]

    var body: some View {
        ScrollView {
            LazyVGrid(columns: Array(repeating: GridItem(), count: 4), spacing: 6) {
                ForEach(tops, id: \.self) { top in
                    Chart {
                        LineMark(x: .value("x", 0), y: .value("y", 0))
                        LineMark(x: .value("x", 1), y: .value("y", top))
                    }
                    .chartXAxis(.hidden)
                    .frame(height: 100)
                }
            }
            HStack {
                ForEach([60.0, 120, 180], id: \.self) { height in
                    Chart {
                        BarMark(x: .value("x", "a"), y: .value("y", 4.3))
                        BarMark(x: .value("x", "b"), y: .value("y", -2.1))
                    }
                    .frame(height: height)
                }
            }
        }
        .padding(8)
    }
}

#Preview {
    ProbeTicks()
}
