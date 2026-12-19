//! Formatting of `Measurement` (ADR-0030). The unit classes are Swift, in the prelude; the
//! conversions a locale asks for (kilometers read as miles in the US) and the unit names are
//! here.

use crate::codable::field;
use crate::formatters::number;
use crate::locale::Locale;
use crate::value::Value;

/// A unit of a locale's system and how to get there: `(symbol, factor, offset)`.
type Conversion = (&'static str, f64, f64);

/// The unit `symbol` is shown in, in the US or elsewhere; `None`: as it is.
fn local_unit(symbol: &str, x: f64, us: bool) -> Option<Conversion> {
    let meters = match symbol {
        "Mm" => 1e6,
        "km" => 1e3,
        "hm" => 1e2,
        "dam" => 10.0,
        "m" => 1.0,
        "dm" => 0.1,
        "cm" => 0.01,
        "mm" => 1e-3,
        "mi" => 1609.344,
        "yd" => 0.9144,
        "ft" => 0.3048,
        "in" => 0.0254,
        _ => 0.0,
    };
    let metric = !matches!(symbol, "mi" | "yd" | "ft" | "in");
    if meters > 0.0 {
        let m = (x * meters).abs();
        return match (us, metric) {
            (true, true) if m >= 804.0 => Some(("mi", meters / 1609.344, 0.0)),
            (true, true) if m >= 0.3048 => Some(("ft", meters / 0.3048, 0.0)),
            (true, true) => Some(("in", meters / 0.0254, 0.0)),
            (false, false) if m >= 900.0 => Some(("km", meters / 1e3, 0.0)),
            (false, false) if m >= 1.0 => Some(("m", meters, 0.0)),
            (false, false) => Some(("cm", meters / 0.01, 0.0)),
            _ => None,
        };
    }
    Some(match (symbol, us) {
        ("°C", true) => ("°F", 1.8, 32.0),
        ("K", true) => ("°F", 1.8, -459.67),
        ("°F", false) => ("°C", 5.0 / 9.0, -160.0 / 9.0),
        ("K", false) => ("°C", 1.0, -273.15),
        ("kg", true) => ("lb", 2.204_622_621_848_776, 0.0),
        ("g", true) => ("oz", 0.035_273_961_949_58, 0.0),
        ("lb", false) => ("kg", 0.453_592_37, 0.0),
        ("oz", false) => ("g", 28.349_523_125, 0.0),
        ("km/h", true) => ("mph", 0.621_371_192_237_334, 0.0),
        ("m/s", true) => ("mph", 2.236_936_292_054_402, 0.0),
        ("m/s", false) => ("km/h", 3.6, 0.0),
        ("mph", false) => ("km/h", 1.609_344, 0.0),
        ("L", true) => ("gal", 0.264_172_052_358_148, 0.0),
        ("mL", true) => ("fl oz", 0.033_814_022_701_843, 0.0),
        ("gal", false) => ("L", 3.785_411_784, 0.0),
        ("fl oz", false) => ("mL", 29.573_529_562_5, 0.0),
        ("m²", true) => ("ft²", 10.763_910_416_71, 0.0),
        ("km²", true) => ("mi²", 0.386_102_158_542_446, 0.0),
        _ => return None,
    })
}

/// One and several of a unit, in English.
fn long_name(symbol: &str) -> Option<(&'static str, &'static str)> {
    Some(match symbol {
        "km" => ("kilometer", "kilometers"),
        "m" => ("meter", "meters"),
        "cm" => ("centimeter", "centimeters"),
        "mm" => ("millimeter", "millimeters"),
        "mi" => ("mile", "miles"),
        "yd" => ("yard", "yards"),
        "ft" => ("foot", "feet"),
        "in" => ("inch", "inches"),
        "°C" => ("degree Celsius", "degrees Celsius"),
        "°F" => ("degree Fahrenheit", "degrees Fahrenheit"),
        "K" => ("kelvin", "kelvins"),
        "kg" => ("kilogram", "kilograms"),
        "g" => ("gram", "grams"),
        "mg" => ("milligram", "milligrams"),
        "lb" => ("pound", "pounds"),
        "oz" => ("ounce", "ounces"),
        "L" => ("liter", "liters"),
        "mL" => ("milliliter", "milliliters"),
        "gal" => ("gallon", "gallons"),
        "cup" => ("cup", "cups"),
        "fl oz" => ("fluid ounce", "fluid ounces"),
        "tbsp" => ("tablespoon", "tablespoons"),
        "tsp" => ("teaspoon", "teaspoons"),
        "km/h" => ("kilometer per hour", "kilometers per hour"),
        "mph" => ("mile per hour", "miles per hour"),
        "m/s" => ("meter per second", "meters per second"),
        "kn" => ("knot", "knots"),
        "hr" => ("hour", "hours"),
        "min" => ("minute", "minutes"),
        "sec" => ("second", "seconds"),
        "kcal" => ("kilocalorie", "kilocalories"),
        "cal" => ("calorie", "calories"),
        "kJ" => ("kilojoule", "kilojoules"),
        "J" => ("joule", "joules"),
        "kWh" => ("kilowatt-hour", "kilowatt-hours"),
        "°" => ("degree", "degrees"),
        "W" => ("watt", "watts"),
        "kW" => ("kilowatt", "kilowatts"),
        "hPa" => ("hectopascal", "hectopascals"),
        "GB" => ("gigabyte", "gigabytes"),
        "MB" => ("megabyte", "megabytes"),
        "kB" => ("kilobyte", "kilobytes"),
        _ => return None,
    })
}

/// How a measurement is written.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Options<'a> {
    /// `wide`, `abbreviated` (default), `narrow`.
    pub(crate) width: &'a str,
    /// The unit given, not the locale's.
    pub(crate) as_provided: bool,
    /// `72°` rather than `72°F`.
    pub(crate) hides_scale: bool,
    /// Digits after the point, when the caller says.
    pub(crate) digits: Option<(usize, usize)>,
}

/// `value` of unit `symbol` as text.
pub(crate) fn write(locale: &Locale, value: &Value, symbol: &str, o: Options<'_>) -> String {
    let x = crate::ops::as_f64(value).unwrap_or(0.0);
    let us = locale.id == crate::locale::EN_US.id;
    let converted = if o.as_provided {
        None
    } else {
        local_unit(symbol, x, us)
    };
    let (v, symbol) = match converted {
        Some((to, factor, offset)) => (Value::Double(x * factor + offset), to),
        None => (value.clone(), symbol),
    };
    let y = crate::ops::as_f64(&v).unwrap_or(0.0);
    let (min, max) = o.digits.unwrap_or(if o.as_provided {
        (0, 6)
    } else {
        // Two significant digits, or all those of the integer part.
        match y.abs() {
            a if a >= 9.95 || a == 0.0 => (0, 0),
            a if a >= 0.995 => (0, 1),
            _ => (0, 2),
        }
    });
    let n = number(&v, false, min, max, true);
    let one = n == "1";
    let n = locale.number(&n);
    let degrees = symbol.starts_with('°');
    if degrees && (o.hides_scale || o.width == "narrow") {
        return format!("{n}°");
    }
    if o.width == "wide"
        && let Some((single, many)) = long_name(symbol)
    {
        return format!("{n} {}", if one { single } else { many });
    }
    if degrees || (o.width == "narrow" && symbol.len() < 3) {
        return format!("{n}{symbol}");
    }
    format!("{n} {symbol}")
}

/// The number and the unit symbol of a `Measurement`.
pub(crate) fn parts(v: &Value) -> Option<(Value, String)> {
    let Value::Struct(s) = v else {
        return None;
    };
    if &*s.ty.name != "Measurement" {
        return None;
    }
    match field(&field(v, "unit"), "symbol") {
        Value::Str(symbol) => Some((field(v, "value"), symbol.to_string())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::{EN_US, by_id};

    #[test]
    fn the_unit_follows_the_locale() {
        let fr = by_id("fr_FR").unwrap_or(&EN_US);
        let w = |l: &Locale, x: f64, s: &str| write(l, &Value::Double(x), s, Options::default());
        assert_eq!(w(&EN_US, 20.0, "°C"), "68°F");
        assert_eq!(w(fr, 20.0, "°C"), "20°C");
        assert_eq!(w(&EN_US, 5.0, "km"), "3.1 mi");
        assert_eq!(w(fr, 10.0, "mi"), "16 km");
        let given = Options {
            as_provided: true,
            width: "wide",
            ..Options::default()
        };
        assert_eq!(
            write(&EN_US, &Value::Double(1.0), "km", given),
            "1 kilometer"
        );
        assert_eq!(
            write(&EN_US, &Value::Double(2.5), "km", given),
            "2.5 kilometers"
        );
        let narrow = Options {
            width: "narrow",
            ..given
        };
        assert_eq!(write(&EN_US, &Value::Int(21), "°C", narrow), "21°");
    }
}
