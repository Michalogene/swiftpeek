// Names of people, units and measurements (ADR-0030). The texts are made in `measure.rs`.

enum PersonNameFormatStyleWidth { case short, medium, long, abbreviated }

struct PersonNameComponents: Hashable {
    var namePrefix: String?
    var givenName: String?
    var middleName: String?
    var familyName: String?
    var nameSuffix: String?
    var nickname: String?
    func formatted() -> String {
        [givenName, familyName].compactMap { $0 }.joined(separator: " ")
    }
}

class PersonNameComponentsFormatter: Formatter {
    enum Style { case `default`, short, medium, long, abbreviated }
    var style: Style = .default
    override init() { super.init() }
    func string(from components: PersonNameComponents) -> String {
        if style == .abbreviated {
            return [components.givenName, components.familyName].compactMap { $0?.first }.map { String($0) }.joined()
        }
        if style == .short { return components.givenName ?? components.familyName ?? "" }
        return components.formatted()
    }
    func personNameComponents(from string: String) -> PersonNameComponents? {
        let words = string.split(separator: " ").map { String($0) }
        if words.isEmpty { return nil }
        var name = PersonNameComponents()
        name.givenName = words.first
        if words.count > 1 { name.familyName = words.last }
        if words.count > 2 { name.middleName = words[1] }
        return name
    }
}

// Measurements.

struct UnitConverterLinear {
    var coefficient: Double
    var constant: Double = 0
    init(coefficient: Double, constant: Double = 0) {
        self.coefficient = coefficient
        self.constant = constant
    }
    func baseUnitValue(fromValue value: Double) -> Double { value * coefficient + constant }
    func value(fromBaseUnitValue value: Double) -> Double { (value - constant) / coefficient }
}

class Unit: Hashable {
    let symbol: String
    init(symbol: String) { self.symbol = symbol }
    static func == (lhs: Unit, rhs: Unit) -> Bool { lhs.symbol == rhs.symbol }
}

class Dimension: Unit {
    let converter: UnitConverterLinear
    init(symbol: String, converter: UnitConverterLinear) {
        self.converter = converter
        super.init(symbol: symbol)
    }
    convenience init(_ symbol: String, _ coefficient: Double, _ constant: Double = 0) {
        self.init(symbol: symbol, converter: UnitConverterLinear(coefficient: coefficient, constant: constant))
    }
}

class UnitLength: Dimension {
    static let megameters = UnitLength("Mm", 1000000)
    static let kilometers = UnitLength("km", 1000)
    static let hectometers = UnitLength("hm", 100)
    static let decameters = UnitLength("dam", 10)
    static let meters = UnitLength("m", 1)
    static let decimeters = UnitLength("dm", 0.1)
    static let centimeters = UnitLength("cm", 0.01)
    static let millimeters = UnitLength("mm", 0.001)
    static let inches = UnitLength("in", 0.0254)
    static let feet = UnitLength("ft", 0.3048)
    static let yards = UnitLength("yd", 0.9144)
    static let miles = UnitLength("mi", 1609.344)
    static let nauticalMiles = UnitLength("NM", 1852)
    static let lightyears = UnitLength("ly", 9.461e+15)
    static func baseUnit() -> UnitLength { meters }
}

class UnitTemperature: Dimension {
    static let kelvin = UnitTemperature("K", 1)
    static let celsius = UnitTemperature("°C", 1, 273.15)
    static let fahrenheit = UnitTemperature("°F", 0.5555555555555556, 255.3722222222222)
    static func baseUnit() -> UnitTemperature { kelvin }
}

class UnitMass: Dimension {
    static let kilograms = UnitMass("kg", 1)
    static let grams = UnitMass("g", 0.001)
    static let milligrams = UnitMass("mg", 0.000001)
    static let micrograms = UnitMass("µg", 0.000000001)
    static let ounces = UnitMass("oz", 0.0283495)
    static let pounds = UnitMass("lb", 0.453592)
    static let stones = UnitMass("st", 6.35029)
    static let metricTons = UnitMass("t", 1000)
    static let shortTons = UnitMass("ton", 907.185)
    static func baseUnit() -> UnitMass { kilograms }
}

class UnitVolume: Dimension {
    static let liters = UnitVolume("L", 1)
    static let deciliters = UnitVolume("dL", 0.1)
    static let centiliters = UnitVolume("cL", 0.01)
    static let milliliters = UnitVolume("mL", 0.001)
    static let cubicMeters = UnitVolume("m³", 1000)
    static let cubicCentimeters = UnitVolume("cm³", 0.001)
    static let teaspoons = UnitVolume("tsp", 0.00492892)
    static let tablespoons = UnitVolume("tbsp", 0.0147868)
    static let fluidOunces = UnitVolume("fl oz", 0.0295735)
    static let cups = UnitVolume("cup", 0.24)
    static let pints = UnitVolume("pt", 0.473176)
    static let quarts = UnitVolume("qt", 0.946353)
    static let gallons = UnitVolume("gal", 3.78541)
    static func baseUnit() -> UnitVolume { liters }
}

class UnitSpeed: Dimension {
    static let metersPerSecond = UnitSpeed("m/s", 1)
    static let kilometersPerHour = UnitSpeed("km/h", 0.277778)
    static let milesPerHour = UnitSpeed("mph", 0.44704)
    static let knots = UnitSpeed("kn", 0.514444)
    static func baseUnit() -> UnitSpeed { metersPerSecond }
}

class UnitDuration: Dimension {
    static let seconds = UnitDuration("sec", 1)
    static let milliseconds = UnitDuration("ms", 0.001)
    static let minutes = UnitDuration("min", 60)
    static let hours = UnitDuration("hr", 3600)
    static func baseUnit() -> UnitDuration { seconds }
}

class UnitEnergy: Dimension {
    static let joules = UnitEnergy("J", 1)
    static let kilojoules = UnitEnergy("kJ", 1000)
    static let kilocalories = UnitEnergy("kcal", 4184)
    static let calories = UnitEnergy("cal", 4.184)
    static let kilowattHours = UnitEnergy("kWh", 3600000)
    static func baseUnit() -> UnitEnergy { joules }
}

class UnitPower: Dimension {
    static let watts = UnitPower("W", 1)
    static let kilowatts = UnitPower("kW", 1000)
    static let megawatts = UnitPower("MW", 1000000)
    static let horsepower = UnitPower("hp", 745.7)
    static func baseUnit() -> UnitPower { watts }
}

class UnitArea: Dimension {
    static let squareMeters = UnitArea("m²", 1)
    static let squareKilometers = UnitArea("km²", 1000000)
    static let squareCentimeters = UnitArea("cm²", 0.0001)
    static let squareFeet = UnitArea("ft²", 0.092903)
    static let squareMiles = UnitArea("mi²", 2589990)
    static let hectares = UnitArea("ha", 10000)
    static let acres = UnitArea("ac", 4046.86)
    static func baseUnit() -> UnitArea { squareMeters }
}

class UnitAngle: Dimension {
    static let degrees = UnitAngle("°", 1)
    static let radians = UnitAngle("rad", 57.29577951308232)
    static let arcMinutes = UnitAngle("ʹ", 0.016667)
    static let arcSeconds = UnitAngle("ʺ", 0.00027778)
    static let revolutions = UnitAngle("rev", 360)
    static func baseUnit() -> UnitAngle { degrees }
}

class UnitPressure: Dimension {
    static let newtonsPerMetersSquared = UnitPressure("N/m²", 1)
    static let hectopascals = UnitPressure("hPa", 100)
    static let kilopascals = UnitPressure("kPa", 1000)
    static let millibars = UnitPressure("mbar", 100)
    static let bars = UnitPressure("bar", 100000)
    static let inchesOfMercury = UnitPressure("inHg", 3386.39)
    static let millimetersOfMercury = UnitPressure("mmHg", 133.322)
    static let poundsForcePerSquareInch = UnitPressure("psi", 6894.76)
    static func baseUnit() -> UnitPressure { newtonsPerMetersSquared }
}

class UnitInformationStorage: Dimension {
    static let bits = UnitInformationStorage("bit", 1)
    static let bytes = UnitInformationStorage("B", 8)
    static let kilobytes = UnitInformationStorage("kB", 8000)
    static let megabytes = UnitInformationStorage("MB", 8000000)
    static let gigabytes = UnitInformationStorage("GB", 8000000000)
    static let terabytes = UnitInformationStorage("TB", 8000000000000)
    static let kibibytes = UnitInformationStorage("KiB", 8192)
    static let mebibytes = UnitInformationStorage("MiB", 8388608)
    static let gibibytes = UnitInformationStorage("GiB", 8589934592)
    static func baseUnit() -> UnitInformationStorage { bits }
}

class UnitFrequency: Dimension {
    static let hertz = UnitFrequency("Hz", 1)
    static let kilohertz = UnitFrequency("kHz", 1000)
    static let megahertz = UnitFrequency("MHz", 1000000)
    static let gigahertz = UnitFrequency("GHz", 1000000000)
    static func baseUnit() -> UnitFrequency { hertz }
}

struct Measurement<UnitType>: Hashable, Comparable {
    var value: Double
    let unit: Unit
    init(value: Double, unit: Unit) {
        self.value = value
        self.unit = unit
    }
    var description: String { "\(value) \(unit.symbol)" }

    func converted(to other: Unit) -> Measurement {
        if unit.symbol == other.symbol { return self }
        let base = unit.converter.baseUnitValue(fromValue: value)
        return Measurement(value: other.converter.value(fromBaseUnitValue: base), unit: other)
    }
    mutating func convert(to other: Unit) {
        self = converted(to: other)
    }
    func formatted() -> String { _formatMeasurement(value, unit.symbol, "abbreviated", false, nil, nil) }
    func formatted(_ style: FormatStyle) -> String { _formatStyled(self, style) }

    static func + (lhs: Measurement, rhs: Measurement) -> Measurement {
        Measurement(value: lhs.value + rhs.converted(to: lhs.unit).value, unit: lhs.unit)
    }
    static func - (lhs: Measurement, rhs: Measurement) -> Measurement {
        Measurement(value: lhs.value - rhs.converted(to: lhs.unit).value, unit: lhs.unit)
    }
    static func * (lhs: Measurement, rhs: Double) -> Measurement {
        Measurement(value: lhs.value * rhs, unit: lhs.unit)
    }
    static func * (lhs: Double, rhs: Measurement) -> Measurement {
        Measurement(value: lhs * rhs.value, unit: rhs.unit)
    }
    static func / (lhs: Measurement, rhs: Double) -> Measurement {
        Measurement(value: lhs.value / rhs, unit: lhs.unit)
    }
    static func < (lhs: Measurement, rhs: Measurement) -> Bool {
        lhs.value < rhs.converted(to: lhs.unit).value
    }
    static func == (lhs: Measurement, rhs: Measurement) -> Bool {
        abs(lhs.value - rhs.converted(to: lhs.unit).value) < 0.000000001
    }
}

class MeasurementFormatter: Formatter {
    struct UnitOptions: OptionSet {
        let rawValue: Int
        static let providedUnit = UnitOptions(rawValue: 1)
        static let naturalScale = UnitOptions(rawValue: 2)
        static let temperatureWithoutUnit = UnitOptions(rawValue: 4)
    }
    var unitOptions: UnitOptions = []
    var unitStyle: Formatter.UnitStyle = .medium
    var locale: Locale?
    var numberFormatter: NumberFormatter = NumberFormatter()

    override init() { super.init() }

    func string(from measurement: Measurement) -> String {
        let width = unitStyle == .long ? "wide" : unitStyle == .short ? "narrow" : "abbreviated"
        let least = numberFormatter.minimumFractionDigits ?? 0
        let text = _formatMeasurement(
            measurement.value, measurement.unit.symbol, width, unitOptions.contains(.providedUnit),
            least, numberFormatter.maximumFractionDigits ?? max(3, least)
        )
        return unitOptions.contains(.temperatureWithoutUnit) ? text.components(separatedBy: "°")[0] + "°" : text
    }
    func string(from unit: Unit) -> String { unit.symbol }
}

class LengthFormatter: Formatter {
    enum Unit { case millimeter, centimeter, meter, kilometer, inch, foot, yard, mile }
    var numberFormatter: NumberFormatter = NumberFormatter()
    var unitStyle: Formatter.UnitStyle = .medium
    override init() { super.init() }
    func string(fromMeters meters: Double) -> String { _formatMeasurement(meters, "m", "abbreviated", false, 0, 3) }
}
