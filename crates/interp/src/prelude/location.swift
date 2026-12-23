// CoreLocation and MapKit values: coordinates, distances, regions, camera positions. A preview
// has no position: the manager answers like a device whose user was not asked yet.

typealias CLLocationDegrees = Double
typealias CLLocationDistance = Double
typealias CLLocationAccuracy = Double
typealias CLLocationSpeed = Double
typealias CLLocationDirection = Double
typealias CLLocationSpeedAccuracy = Double
typealias CLLocationDirectionAccuracy = Double

let kCLLocationAccuracyBestForNavigation: Double = -2
let kCLLocationAccuracyBest: Double = -1
let kCLLocationAccuracyNearestTenMeters: Double = 10
let kCLLocationAccuracyHundredMeters: Double = 100
let kCLLocationAccuracyKilometer: Double = 1000
let kCLLocationAccuracyThreeKilometers: Double = 3000
let kCLLocationAccuracyReduced: Double = 1000000
let kCLDistanceFilterNone: Double = -1

struct CLLocationCoordinate2D {
    var latitude: Double
    var longitude: Double
    init(latitude: Double, longitude: Double) {
        self.latitude = latitude
        self.longitude = longitude
    }
    init() {
        latitude = 0
        longitude = 0
    }
}

func CLLocationCoordinate2DMake(_ latitude: Double, _ longitude: Double) -> CLLocationCoordinate2D {
    CLLocationCoordinate2D(latitude: latitude, longitude: longitude)
}
func CLLocationCoordinate2DIsValid(_ coord: CLLocationCoordinate2D) -> Bool {
    abs(coord.latitude) <= 90 && abs(coord.longitude) <= 180
}
let kCLLocationCoordinate2DInvalid = CLLocationCoordinate2D(latitude: -180, longitude: -180)

class CLLocation {
    let coordinate: CLLocationCoordinate2D
    let altitude: Double
    let ellipsoidalAltitude: Double
    let horizontalAccuracy: Double
    let verticalAccuracy: Double
    let course: Double
    let courseAccuracy: Double = -1
    let speed: Double
    let speedAccuracy: Double = -1
    let timestamp: Date
    let floor: Int? = nil

    init(latitude: Double, longitude: Double) {
        coordinate = CLLocationCoordinate2D(latitude: latitude, longitude: longitude)
        altitude = 0
        ellipsoidalAltitude = 0
        horizontalAccuracy = 0
        verticalAccuracy = -1
        course = -1
        speed = -1
        timestamp = Date()
    }
    init(coordinate: CLLocationCoordinate2D, altitude: Double, horizontalAccuracy: Double, verticalAccuracy: Double, course: Double = -1, speed: Double = -1, timestamp: Date) {
        self.coordinate = coordinate
        self.altitude = altitude
        self.ellipsoidalAltitude = altitude
        self.horizontalAccuracy = horizontalAccuracy
        self.verticalAccuracy = verticalAccuracy
        self.course = course
        self.speed = speed
        self.timestamp = timestamp
    }

    // The geodesic on the WGS 84 ellipsoid (Vincenty's formula), in meters.
    func distance(from location: CLLocation) -> Double {
        let a = 6378137.0
        let f = 1 / 298.257223563
        let b = a * (1 - f)
        let rad = Double.pi / 180
        let l = (location.coordinate.longitude - coordinate.longitude) * rad
        let u1 = atan((1 - f) * tan(coordinate.latitude * rad))
        let u2 = atan((1 - f) * tan(location.coordinate.latitude * rad))
        let (sinU1, cosU1) = (sin(u1), cos(u1))
        let (sinU2, cosU2) = (sin(u2), cos(u2))
        var lambda = l
        var rounds = 0
        while rounds < 60 {
            rounds += 1
            let (sinL, cosL) = (sin(lambda), cos(lambda))
            let x = cosU2 * sinL
            let y = cosU1 * sinU2 - sinU1 * cosU2 * cosL
            let sinS = (x * x + y * y).squareRoot()
            if sinS == 0 { return 0 }
            let cosS = sinU1 * sinU2 + cosU1 * cosU2 * cosL
            let sigma = atan2(sinS, cosS)
            let sinA = cosU1 * cosU2 * sinL / sinS
            let cos2A = 1 - sinA * sinA
            let cosM = cos2A == 0 ? 0 : cosS - 2 * sinU1 * sinU2 / cos2A
            let c = f / 16 * cos2A * (4 + f * (4 - 3 * cos2A))
            let previous = lambda
            lambda = l + (1 - c) * f * sinA * (sigma + c * sinS * (cosM + c * cosS * (2 * cosM * cosM - 1)))
            if abs(lambda - previous) < 1e-12 || rounds == 60 {
                let u = cos2A * (a * a - b * b) / (b * b)
                let p = 1 + u / 16384 * (4096 + u * (u * (320 - 175 * u) - 768))
                let q = u / 1024 * (256 + u * (u * (74 - 47 * u) - 128))
                let t = q / 6 * cosM * (4 * sinS * sinS - 3) * (4 * cosM * cosM - 3)
                let d = q * sinS * (cosM + q / 4 * (cosS * (2 * cosM * cosM - 1) - t))
                return b * p * (sigma - d)
            }
        }
        return 0
    }
}

class CLHeading {
    var magneticHeading: Double = 0
    var trueHeading: Double = -1
    var headingAccuracy: Double = -1
}

class CLRegion {
    let identifier: String
    var notifyOnEntry = true
    var notifyOnExit = true
    init(identifier: String) { self.identifier = identifier }
}
class CLCircularRegion: CLRegion {
    let center: CLLocationCoordinate2D
    let radius: Double
    init(center: CLLocationCoordinate2D, radius: Double, identifier: String) {
        self.center = center
        self.radius = radius
        super.init(identifier: identifier)
    }
    func contains(_ coordinate: CLLocationCoordinate2D) -> Bool {
        let a = CLLocation(latitude: center.latitude, longitude: center.longitude)
        let b = CLLocation(latitude: coordinate.latitude, longitude: coordinate.longitude)
        return a.distance(from: b) <= radius
    }
}

enum CLAuthorizationStatus: Int { case notDetermined, restricted, denied, authorizedAlways, authorizedWhenInUse }
enum CLAccuracyAuthorization: Int { case fullAccuracy, reducedAccuracy }
enum CLActivityType: Int { case other = 1, automotiveNavigation, fitness, otherNavigation, airborne }

protocol CLLocationManagerDelegate {}

class CLLocationManager {
    var delegate: Any?
    var desiredAccuracy: Double = -1
    var distanceFilter: Double = -1
    var activityType: CLActivityType = CLActivityType.other
    var pausesLocationUpdatesAutomatically = true
    var allowsBackgroundLocationUpdates = false
    var showsBackgroundLocationIndicator = false
    var location: CLLocation? { nil }
    var heading: CLHeading? { nil }
    var monitoredRegions: [CLRegion] { [] }
    var maximumRegionMonitoringDistance: Double { 200000 }
    var authorizationStatus: CLAuthorizationStatus { CLAuthorizationStatus.notDetermined }
    var accuracyAuthorization: CLAccuracyAuthorization { CLAccuracyAuthorization.fullAccuracy }
    init() {}
    static func authorizationStatus() -> CLAuthorizationStatus { CLAuthorizationStatus.notDetermined }
    static func locationServicesEnabled() -> Bool { true }
    static func headingAvailable() -> Bool { false }
    static func significantLocationChangeMonitoringAvailable() -> Bool { true }
    static func isMonitoringAvailable(for region: Any) -> Bool { true }
    func requestWhenInUseAuthorization() {}
    func requestAlwaysAuthorization() {}
    func requestTemporaryFullAccuracyAuthorization(withPurposeKey key: String) {}
    func requestLocation() {}
    func startUpdatingLocation() {}
    func stopUpdatingLocation() {}
    func startUpdatingHeading() {}
    func stopUpdatingHeading() {}
    func startMonitoringSignificantLocationChanges() {}
    func stopMonitoringSignificantLocationChanges() {}
    func startMonitoring(for region: CLRegion) {}
    func stopMonitoring(for region: CLRegion) {}
    func requestState(for region: CLRegion) {}
    func startMonitoringVisits() {}
    func stopMonitoringVisits() {}
}

// MapKit.

struct MKCoordinateSpan {
    var latitudeDelta: Double
    var longitudeDelta: Double
    init(latitudeDelta: Double = 0, longitudeDelta: Double = 0) {
        self.latitudeDelta = latitudeDelta
        self.longitudeDelta = longitudeDelta
    }
}

struct MKCoordinateRegion {
    var center: CLLocationCoordinate2D
    var span: MKCoordinateSpan
    init() {
        center = CLLocationCoordinate2D()
        span = MKCoordinateSpan()
    }
    init(center: CLLocationCoordinate2D, span: MKCoordinateSpan) {
        self.center = center
        self.span = span
    }
    init(center: CLLocationCoordinate2D, latitudinalMeters: Double, longitudinalMeters: Double) {
        self.center = center
        let meters = 111319.49
        let narrowing = max(cos(center.latitude * Double.pi / 180), 0.01)
        self.span = MKCoordinateSpan(latitudeDelta: latitudinalMeters / meters, longitudeDelta: longitudinalMeters / (meters * narrowing))
    }
}

func MKCoordinateRegionMakeWithDistance(_ center: CLLocationCoordinate2D, _ latitudinalMeters: Double, _ longitudinalMeters: Double) -> MKCoordinateRegion {
    MKCoordinateRegion(center: center, latitudinalMeters: latitudinalMeters, longitudinalMeters: longitudinalMeters)
}

struct MKMapPoint {
    var x: Double
    var y: Double
}

struct MapCamera {
    var centerCoordinate: CLLocationCoordinate2D
    var distance: Double
    var heading: Double
    var pitch: Double
    init(centerCoordinate: CLLocationCoordinate2D, distance: Double, heading: Double = 0, pitch: Double = 0) {
        self.centerCoordinate = centerCoordinate
        self.distance = distance
        self.heading = heading
        self.pitch = pitch
    }
}

struct MapCameraPosition {
    var region: MKCoordinateRegion?
    var camera: MapCamera?
    var rect: Any?
    var item: Any?
    var followsUserLocation = false
    var followsUserHeading = false
    var positionedByUser = false
    var fallbackPosition: Any?
    static var automatic: MapCameraPosition { MapCameraPosition() }
    static func region(_ region: MKCoordinateRegion) -> MapCameraPosition { MapCameraPosition(region: region) }
    static func camera(_ camera: MapCamera) -> MapCameraPosition { MapCameraPosition(camera: camera) }
    static func rect(_ rect: Any) -> MapCameraPosition { MapCameraPosition(rect: rect) }
    static func item(_ item: Any, allowsAutomaticPitch: Bool = true) -> MapCameraPosition { MapCameraPosition(item: item) }
    static func userLocation(followsHeading: Bool = false, fallback: MapCameraPosition) -> MapCameraPosition {
        MapCameraPosition(followsUserLocation: true, followsUserHeading: followsHeading, fallbackPosition: fallback)
    }
}
