import SwiftUI

struct HourlyForecast: Identifiable {
    let id: Int
    let hour: String
    let symbol: String
    let temperature: Int
}

struct WeatherView: View {
    let city = "Lisbon"
    let temperature = 21
    let condition = "Mostly Sunny"
    let high = 24
    let low = 15

    let hourly: [HourlyForecast] = [
        HourlyForecast(id: 0, hour: "Now", symbol: "sun.max.fill", temperature: 21),
        HourlyForecast(id: 1, hour: "14", symbol: "sun.max.fill", temperature: 22),
        HourlyForecast(id: 2, hour: "15", symbol: "cloud.sun.fill", temperature: 23),
        HourlyForecast(id: 3, hour: "16", symbol: "cloud.sun.fill", temperature: 23),
        HourlyForecast(id: 4, hour: "17", symbol: "cloud.fill", temperature: 22),
        HourlyForecast(id: 5, hour: "18", symbol: "cloud.drizzle.fill", temperature: 20),
        HourlyForecast(id: 6, hour: "19", symbol: "cloud.rain.fill", temperature: 18),
    ]

    var body: some View {
        ZStack {
            LinearGradient(
                colors: [Color(red: 0.24, green: 0.51, blue: 0.86), Color(red: 0.49, green: 0.75, blue: 0.96)],
                startPoint: .top,
                endPoint: .bottom
            )
            .ignoresSafeArea()

            VStack(spacing: 4) {
                Text(city)
                    .font(.largeTitle)
                Text("\(temperature)°")
                    .font(.system(size: 96, weight: .thin))
                Text(condition)
                    .font(.title3.weight(.medium))
                Text("H:\(high)°  L:\(low)°")
                    .font(.headline)

                VStack(alignment: .leading, spacing: 8) {
                    Label("HOURLY FORECAST", systemImage: "clock")
                        .font(.caption.weight(.semibold))
                        .opacity(0.7)
                    Divider()
                        .overlay(.white.opacity(0.4))
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 22) {
                            ForEach(hourly) { item in
                                VStack(spacing: 10) {
                                    Text(item.hour)
                                        .font(.subheadline.weight(.medium))
                                    Image(systemName: item.symbol)
                                        .symbolRenderingMode(.multicolor)
                                        .font(.title2)
                                        .frame(height: 28)
                                    Text("\(item.temperature)°")
                                        .font(.title3.weight(.medium))
                                }
                            }
                        }
                    }
                }
                .padding()
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16))
                .padding(.top, 32)

                Spacer()
            }
            .foregroundStyle(.white)
            .padding()
        }
    }
}

#Preview {
    WeatherView()
}
