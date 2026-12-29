import SwiftUI

/// One night, from 19:00 to 05:00, and what the flower does during it.
struct Night {
    static let length = 600.0

    var minute: Double {
        didSet { minute = min(max(minute, 0), Night.length) }
    }

    /// 0 in the evening, 1 at dawn.
    var progress: Double { minute / Night.length }

    /// The time, to the nearest five minutes: "23:40".
    var clock: String {
        let total = 19 * 60 + Int((minute / 5).rounded()) * 5
        return String(format: "%02d:%02d", total / 60 % 24, total % 60)
    }

    /// How open the flower is at a minute of the night, from 0 to 1.
    static func openness(at minute: Double) -> Double {
        ease(24, 330, minute) * (1 - 0.72 * ease(440, 600, minute))
    }

    var openness: Double { Night.openness(at: minute) }

    /// One picture every five minutes.
    var frame: Int { Int((minute / 5).rounded()) }

    var stage: Stage {
        switch minute {
        case ..<70: .closed
        case ..<225: .opening
        case ..<455: .open
        case ..<570: .closing
        default: .over
        }
    }

    private static func ease(_ from: Double, _ to: Double, _ x: Double) -> Double {
        let t = min(max((x - from) / (to - from), 0), 1)
        return t * t * (3 - 2 * t)
    }
}

enum Stage {
    case closed, opening, open, closing, over

    var title: String {
        switch self {
        case .closed: "Still closed"
        case .opening: "Opening now"
        case .open: "Wide open"
        case .closing: "Closing"
        case .over: "Gone by sunrise"
        }
    }

    var line: String {
        switch self {
        case .closed: "The bud lifts its head at dusk. Give it an hour."
        case .opening: "The petals are moving. Stay, and you will see it."
        case .open: "Each flower lasts a single night. This is the night."
        case .closing: "The scent is fading. A few minutes left to look."
        case .over: "Another bud is on its way. We will tell you when."
        }
    }
}

/// The color of the sky, hour by hour. Every sky starts at dusk and ends at dawn;
/// only the middle of the night changes.
struct NightSky {
    let late: RGB
    let midnight: RGB
    let deep: RGB

    static let cobalt = NightSky(late: 0x5A1FB0, midnight: 0x1531CE, deep: 0x0C1F94)
    static let garnet = NightSky(late: 0x9B1348, midnight: 0x8E0B2C, deep: 0x5C0620)
    static let fern = NightSky(late: 0x14606B, midnight: 0x00614A, deep: 0x003F33)

    init(late: Int, midnight: Int, deep: Int) {
        self.late = RGB(late)
        self.midnight = RGB(midnight)
        self.deep = RGB(deep)
    }

    /// Dark enough to be read on the cream button.
    func ink(at minute: Double) -> RGB {
        color(at: minute).mixed(with: RGB(0x000000), by: 0.22)
    }

    func color(at minute: Double) -> RGB {
        let stops: [(Double, RGB)] = [
            (0, RGB(0xE85A12)), (90, RGB(0xC4204F)), (185, late), (265, midnight),
            (430, deep), (530, RGB(0x4B4FB4)), (600, RGB(0xC9627C)),
        ]
        for i in 1..<stops.count where minute <= stops[i].0 {
            let (from, a) = stops[i - 1]
            let (to, b) = stops[i]
            return a.mixed(with: b, by: (minute - from) / (to - from))
        }
        return RGB(0xC9627C)
    }
}

struct RGB {
    var red, green, blue: Double

    init(red: Double, green: Double, blue: Double) {
        self.red = red
        self.green = green
        self.blue = blue
    }

    init(_ hex: Int) {
        red = Double(hex >> 16 & 0xFF) / 255
        green = Double(hex >> 8 & 0xFF) / 255
        blue = Double(hex & 0xFF) / 255
    }

    func mixed(with other: RGB, by t: Double) -> RGB {
        RGB(
            red: red + (other.red - red) * t,
            green: green + (other.green - green) * t,
            blue: blue + (other.blue - blue) * t
        )
    }

    var color: Color { Color(red: red, green: green, blue: blue) }
}
