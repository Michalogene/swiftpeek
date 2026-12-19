import SwiftUI

struct Forecast: Equatable, Sendable {
    struct Hour: Identifiable, Equatable, Sendable {
        let id: Int
        let date: Date
        let temperature: Double
        let symbol: String
        let precipitationChance: Double
    }

    let city: String
    let currentTemperature: Double
    let feelsLike: Double
    let condition: String
    let symbol: String
    let high: Double
    let low: Double
    let humidity: Double
    let windSpeed: Double
    let hours: [Hour]
}

enum WeatherError: LocalizedError {
    case offline

    var errorDescription: String? {
        "You appear to be offline."
    }
}

protocol WeatherProviding: Sendable {
    func forecast(for city: String) async throws -> Forecast
}

struct SampleWeatherService: WeatherProviding {
    func forecast(for city: String) async throws -> Forecast {
        try await Task.sleep(for: .seconds(1.6))
        let now = Date.now
        let calendar = Calendar.current
        let symbols = [
            "sun.max.fill", "sun.max.fill", "cloud.sun.fill", "cloud.sun.fill",
            "cloud.rain.fill", "cloud.rain.fill", "cloud.fill", "cloud.fill",
            "sun.max.fill", "sun.max.fill", "moon.stars.fill", "moon.fill"
        ]
        let hours = (0..<12).map { index in
            Forecast.Hour(
                id: index,
                date: calendar.date(byAdding: .hour, value: index, to: now) ?? now,
                temperature: 18 + Double(index % 6) * 1.5,
                symbol: symbols[index],
                precipitationChance: index % 4 == 2 ? 0.6 : 0.1
            )
        }
        return Forecast(
            city: city,
            currentTemperature: 26,
            feelsLike: 27,
            condition: "Mostly sunny",
            symbol: "sun.max.fill",
            high: 28,
            low: 17,
            humidity: 0.42,
            windSpeed: 14,
            hours: hours
        )
    }
}

struct FailingWeatherService: WeatherProviding {
    func forecast(for city: String) async throws -> Forecast {
        try await Task.sleep(for: .seconds(1.0))
        throw WeatherError.offline
    }
}

enum LoadState<Value> {
    case idle
    case loading
    case loaded(Value)
    case failed(String)
}

@Observable
@MainActor
final class WeatherModel {
    private(set) var state: LoadState<Forecast> = .idle
    var city = "Lisbon"
    private let service: any WeatherProviding

    var hasForecast: Bool {
        if case .loaded = state {
            return true
        }
        return false
    }

    init(service: any WeatherProviding = SampleWeatherService()) {
        self.service = service
    }

    func load() async {
        if !hasForecast {
            state = .loading
        }
        do {
            let forecast = try await service.forecast(for: city)
            state = .loaded(forecast)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }
}

struct WeatherHome: View {
    @State private var model: WeatherModel

    init(service: any WeatherProviding = SampleWeatherService()) {
        _model = State(initialValue: WeatherModel(service: service))
    }

    var body: some View {
        ZStack {
            backgroundGradient
            switch model.state {
            case .idle, .loading:
                loadingView
            case .loaded(let forecast):
                content(forecast)
            case .failed(let message):
                ContentUnavailableView {
                    Label("Couldn't load weather", systemImage: "cloud.bolt.rain")
                } description: {
                    Text(message)
                } actions: {
                    Button("Try again") {
                        Task { await model.load() }
                    }
                    .buttonStyle(.borderedProminent)
                }
                .foregroundStyle(.white)
            }
        }
        .ignoresSafeArea()
        .animation(.smooth, value: model.hasForecast)
        .task {
            await model.load()
        }
    }

    private var backgroundGradient: some View {
        LinearGradient(colors: gradientColors, startPoint: .top, endPoint: .bottom)
            .animation(.easeInOut(duration: 1.2), value: model.hasForecast)
    }

    private var gradientColors: [Color] {
        if case .loaded(let forecast) = model.state, forecast.currentTemperature >= 24 {
            return [Color.orange, Color(red: 0.95, green: 0.45, blue: 0.30)]
        }
        return [Color(red: 0.25, green: 0.55, blue: 0.95), Color(red: 0.55, green: 0.80, blue: 1.0)]
    }

    private var loadingView: some View {
        VStack(spacing: 16) {
            ProgressView()
                .controlSize(.large)
                .tint(.white)
            Text("Fetching the latest forecast")
                .font(.subheadline)
                .foregroundStyle(.white.opacity(0.8))
        }
    }

    private func content(_ forecast: Forecast) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                header(forecast)
                hourlyStrip(forecast.hours)
                detailGrid(forecast)
            }
            .foregroundStyle(.white)
            .padding(.horizontal, 20)
            .padding(.top, 80)
            .padding(.bottom, 40)
        }
        .scrollIndicators(.hidden)
        .refreshable {
            await model.load()
        }
    }

    private func header(_ forecast: Forecast) -> some View {
        VStack(spacing: 4) {
            Text(forecast.city)
                .font(.title2.weight(.semibold))
            Text("\(Int(forecast.currentTemperature.rounded()))°")
                .font(.system(size: 96, weight: .thin))
                .contentTransition(.numericText())
            Label(forecast.condition, systemImage: forecast.symbol)
                .font(.title3)
            Text("H:\(Int(forecast.high))°  L:\(Int(forecast.low))°")
                .font(.subheadline.monospacedDigit())
                .opacity(0.85)
        }
        .frame(maxWidth: .infinity)
    }

    private func hourlyStrip(_ hours: [Forecast.Hour]) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("Hourly forecast", systemImage: "clock")
                .font(.footnote.weight(.semibold))
                .textCase(.uppercase)
                .opacity(0.8)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 14) {
                    ForEach(hours) { hour in
                        VStack(spacing: 10) {
                            Text(hour.date, format: .dateTime.hour())
                                .font(.caption.weight(.medium))
                            Image(systemName: hour.symbol)
                                .symbolRenderingMode(.multicolor)
                                .font(.title2)
                            Text("\(Int(hour.temperature))°")
                                .font(.headline.monospacedDigit())
                            Text(hour.precipitationChance, format: .percent.precision(.fractionLength(0)))
                                .font(.caption2)
                                .opacity(hour.precipitationChance > 0.3 ? 1 : 0.4)
                        }
                        .frame(width: 64)
                        .padding(.vertical, 14)
                        .background(Color.white.opacity(0.14), in: RoundedRectangle(cornerRadius: 20))
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.viewAligned)
        }
    }

    private func detailGrid(_ forecast: Forecast) -> some View {
        LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 14) {
            detailTile(title: "Feels like", value: "\(Int(forecast.feelsLike))°", symbol: "thermometer.medium")
            detailTile(
                title: "Humidity",
                value: forecast.humidity.formatted(.percent.precision(.fractionLength(0))),
                symbol: "humidity.fill"
            )
            detailTile(title: "Wind", value: "\(Int(forecast.windSpeed)) km/h", symbol: "wind")
            detailTile(title: "Range", value: "\(Int(forecast.low))° to \(Int(forecast.high))°", symbol: "arrow.up.arrow.down")
        }
    }

    private func detailTile(title: String, value: String, symbol: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(title, systemImage: symbol)
                .font(.footnote.weight(.semibold))
                .opacity(0.8)
            Text(value)
                .font(.title2.weight(.medium))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(Color.white.opacity(0.14), in: RoundedRectangle(cornerRadius: 20))
    }
}

#Preview {
    WeatherHome()
}

#Preview("Offline") {
    WeatherHome(service: FailingWeatherService())
}
