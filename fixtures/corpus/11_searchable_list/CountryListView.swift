import SwiftUI

struct Country: Identifiable, Hashable {
    var id: String { code }
    let code: String
    let name: String
    let capital: String
    let population: Double

    var flag: String {
        code.unicodeScalars
            .compactMap { UnicodeScalar(127_397 + $0.value) }
            .map { String($0) }
            .joined()
    }
}

struct CountryListView: View {
    @State private var query = ""

    private let countries = [
        Country(code: "BR", name: "Brazil", capital: "Brasília", population: 216.4),
        Country(code: "CA", name: "Canada", capital: "Ottawa", population: 40.1),
        Country(code: "FR", name: "France", capital: "Paris", population: 68.2),
        Country(code: "IN", name: "India", capital: "New Delhi", population: 1_438.1),
        Country(code: "JP", name: "Japan", capital: "Tokyo", population: 124.5),
        Country(code: "KE", name: "Kenya", capital: "Nairobi", population: 55.1),
        Country(code: "NZ", name: "New Zealand", capital: "Wellington", population: 5.2),
        Country(code: "PT", name: "Portugal", capital: "Lisbon", population: 10.6),
    ]

    private var results: [Country] {
        guard !query.isEmpty else { return countries }
        return countries.filter {
            $0.name.localizedCaseInsensitiveContains(query)
                || $0.capital.localizedCaseInsensitiveContains(query)
        }
    }

    var body: some View {
        NavigationStack {
            List(results) { country in
                HStack(spacing: 12) {
                    Text(country.flag)
                        .font(.largeTitle)
                    VStack(alignment: .leading) {
                        Text(country.name)
                            .font(.headline)
                        Text(country.capital)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Text("\(country.population, specifier: "%.1f") M")
                        .font(.callout.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
            .overlay {
                if results.isEmpty {
                    ContentUnavailableView.search(text: query)
                }
            }
            .searchable(text: $query, prompt: "Country or capital")
            .navigationTitle("Countries")
        }
    }
}

#Preview {
    CountryListView()
}
