// The application, the device and its services (ADR-0033): what an app reads on an iPhone in
// the foreground. There is no other application, no window scene and no motor.

class UIResponder: NSObject {
    static let keyboardWillShowNotification = Notification.Name("UIKeyboardWillShowNotification")
    static let keyboardDidShowNotification = Notification.Name("UIKeyboardDidShowNotification")
    static let keyboardWillHideNotification = Notification.Name("UIKeyboardWillHideNotification")
    static let keyboardDidHideNotification = Notification.Name("UIKeyboardDidHideNotification")
    static let keyboardWillChangeFrameNotification = Notification.Name("UIKeyboardWillChangeFrameNotification")
    static let keyboardFrameEndUserInfoKey = "UIKeyboardFrameEndUserInfoKey"
    static let keyboardAnimationDurationUserInfoKey = "UIKeyboardAnimationDurationUserInfoKey"
    static func resignFirstResponder() {}
}

enum UIBackgroundRefreshStatus: Int { case restricted, denied, available }

class UIApplication: UIResponder {
    enum State: Int { case active, inactive, background }
    struct OpenExternalURLOptionsKey: Hashable { static let universalLinksOnly = OpenExternalURLOptionsKey() }
    struct LaunchOptionsKey: Hashable {}
    struct OpenURLOptionsKey: Hashable {}

    static let shared = UIApplication()
    static let openSettingsURLString = "app-settings:"
    static let openNotificationSettingsURLString = "app-settings:notifications"
    static let didBecomeActiveNotification = Notification.Name("UIApplicationDidBecomeActiveNotification")
    static let willResignActiveNotification = Notification.Name("UIApplicationWillResignActiveNotification")
    static let didEnterBackgroundNotification = Notification.Name("UIApplicationDidEnterBackgroundNotification")
    static let willEnterForegroundNotification = Notification.Name("UIApplicationWillEnterForegroundNotification")
    static let willTerminateNotification = Notification.Name("UIApplicationWillTerminateNotification")
    static let didReceiveMemoryWarningNotification = Notification.Name("UIApplicationDidReceiveMemoryWarningNotification")
    static let significantTimeChangeNotification = Notification.Name("UIApplicationSignificantTimeChangeNotification")
    static let backgroundRefreshStatusDidChangeNotification = Notification.Name("UIApplicationBackgroundRefreshStatusDidChangeNotification")
    static let userDidTakeScreenshotNotification = Notification.Name("UIApplicationUserDidTakeScreenshotNotification")

    var applicationState: State = .active
    var backgroundRefreshStatus: UIBackgroundRefreshStatus = .available
    var applicationIconBadgeNumber = 0
    var isIdleTimerDisabled = false
    var isProtectedDataAvailable = true
    var isRegisteredForRemoteNotifications = false
    var supportsAlternateIcons = true
    var alternateIconName: String?
    var delegate: Any?
    var connectedScenes: [UIWindowScene] = []
    var windows: [UIWindow] = []
    var keyWindow: UIWindow?
    var backgroundTimeRemaining: Double = 1_000_000
    var shortcutItems: [Any]?
    var preferredContentSizeCategory: UIContentSizeCategory { UITraitCollection.current.preferredContentSizeCategory }

    func canOpenURL(_ url: URL) -> Bool { url.scheme == "https" || url.scheme == "http" }
    func open(_ url: URL, options: [AnyHashable: Any] = [:], completionHandler: ((Bool) -> Void)? = nil) {
        _openURL(url)
        completionHandler?(true)
    }
    func openURL(_ url: URL) { _openURL(url) }
    func sendAction(_ action: Any, to target: Any?, from sender: Any?, for event: Any?) -> Bool { false }
    func setAlternateIconName(_ name: String?, completionHandler: ((Error?) -> Void)? = nil) {
        alternateIconName = name
        completionHandler?(nil)
    }
    func registerForRemoteNotifications() {}
    func unregisterForRemoteNotifications() {}
    func beginBackgroundTask(withName name: String? = nil, expirationHandler: Any? = nil) -> Int { 0 }
    func endBackgroundTask(_ identifier: Int) {}
    func beginReceivingRemoteControlEvents() {}
    func endReceivingRemoteControlEvents() {}
    func requestSceneSessionActivation(_ session: Any?, userActivity: Any?, options: Any?, errorHandler: Any? = nil) {}
}

struct UIBackgroundTaskIdentifier: Hashable {
    static let invalid = 0
}

class UIWindowScene: UIResponder {
    var windows: [UIWindow] = []
    var keyWindow: UIWindow?
    var screen: UIScreen { UIScreen.main }
}

class UIWindow: UIResponder {
    var isKeyWindow = false
    var safeAreaInsets = UIEdgeInsets()
    var bounds: CGRect { UIScreen.main.bounds }
}

class UIScreen: NSObject {
    static let main = UIScreen()
    static let screens: [UIScreen] = [main]
    static let brightnessDidChangeNotification = Notification.Name("UIScreenBrightnessDidChangeNotification")
    static let capturedDidChangeNotification = Notification.Name("UIScreenCapturedDidChangeNotification")
    var bounds: CGRect { CGRect(origin: .zero, size: _screenSize()) }
    var nativeBounds: CGRect {
        let size = _screenSize()
        return CGRect(x: 0, y: 0, width: size.width * scale, height: size.height * scale)
    }
    var scale: CGFloat { _screenScale() }
    var nativeScale: CGFloat { _screenScale() }
    var brightness: CGFloat = 0.5
    var isCaptured = false
    var maximumFramesPerSecond = 60
    var traitCollection: UITraitCollection { UITraitCollection.current }
}

enum UIDeviceOrientation: Int {
    case unknown, portrait, portraitUpsideDown, landscapeLeft, landscapeRight, faceUp, faceDown
    var isPortrait: Bool { self == .portrait || self == .portraitUpsideDown }
    var isLandscape: Bool { self == .landscapeLeft || self == .landscapeRight }
    var isFlat: Bool { self == .faceUp || self == .faceDown }
    var isValidInterfaceOrientation: Bool { isPortrait || isLandscape }
}

enum UIInterfaceOrientation: Int {
    case unknown, portrait, portraitUpsideDown, landscapeRight, landscapeLeft
    var isPortrait: Bool { self == .portrait || self == .portraitUpsideDown }
    var isLandscape: Bool { self == .landscapeLeft || self == .landscapeRight }
}

class UIDevice: NSObject {
    enum BatteryState: Int { case unknown, unplugged, charging, full }
    static let current = UIDevice()
    static let orientationDidChangeNotification = Notification.Name("UIDeviceOrientationDidChangeNotification")
    static let batteryLevelDidChangeNotification = Notification.Name("UIDeviceBatteryLevelDidChangeNotification")
    static let batteryStateDidChangeNotification = Notification.Name("UIDeviceBatteryStateDidChangeNotification")
    var name = "iPhone"
    var model = "iPhone"
    var localizedModel = "iPhone"
    var systemName = "iOS"
    var systemVersion = "18.0"
    var userInterfaceIdiom: UIUserInterfaceIdiom = .phone
    var identifierForVendor: UUID?
    var isBatteryMonitoringEnabled = false
    var batteryLevel: Float = -1
    var batteryState: BatteryState = .unknown
    var isMultitaskingSupported = true
    var isProximityMonitoringEnabled = false
    var orientation: UIDeviceOrientation {
        let size = _screenSize()
        return size.width > size.height ? .landscapeLeft : .portrait
    }
    func beginGeneratingDeviceOrientationNotifications() {}
    func endGeneratingDeviceOrientationNotifications() {}
    func playInputClick() {}
}

class UIPasteboard: NSObject {
    static let general = UIPasteboard()
    static let changedNotification = Notification.Name("UIPasteboardChangedNotification")
    var _items: [Any] = []
    var changeCount = 0
    init() {}
    init(name: Any, create: Bool) {}
    func _set(_ items: [Any]) {
        _items = items
        changeCount += 1
    }
    var string: String? {
        get { _items.compactMap { $0 as? String }.first }
        set { _set(newValue == nil ? [] : [newValue!]) }
    }
    var strings: [String]? {
        get { _items.compactMap { $0 as? String } }
        set { _set(newValue ?? []) }
    }
    var url: URL? {
        get { _items.compactMap { $0 as? URL }.first }
        set { _set(newValue == nil ? [] : [newValue!]) }
    }
    var image: UIImage? {
        get { _items.compactMap { $0 as? UIImage }.first }
        set { _set(newValue == nil ? [] : [newValue!]) }
    }
    var items: [[String: Any]] {
        get { [] }
        set { _set(newValue) }
    }
    var numberOfItems: Int { _items.count }
    var hasStrings: Bool { string != nil }
    var hasURLs: Bool { url != nil }
    var hasImages: Bool { image != nil }
    func setValue(_ value: Any, forPasteboardType type: String) { _set([value]) }
    func setData(_ data: Data, forPasteboardType type: String) { _set([data]) }
    func setItems(_ items: [Any], options: Any? = nil) { _set(items) }
    func setObjects(_ objects: [Any]) { _set(objects) }
}

// Haptics.

class UIFeedbackGenerator: NSObject {
    func prepare() {}
}

class UIImpactFeedbackGenerator: UIFeedbackGenerator {
    enum FeedbackStyle: Int { case light, medium, heavy, soft, rigid }
    init(style: FeedbackStyle = .medium) {}
    init(style: FeedbackStyle, view: Any) {}
    func impactOccurred(intensity: CGFloat = 1) {}
    func impactOccurred(intensity: CGFloat = 1, at location: CGPoint) {}
}

class UINotificationFeedbackGenerator: UIFeedbackGenerator {
    enum FeedbackType: Int { case success, warning, error }
    func notificationOccurred(_ type: FeedbackType) {}
}

class UISelectionFeedbackGenerator: UIFeedbackGenerator {
    func selectionChanged() {}
}

// Local authentication and motion: a device without a passcode and without sensors.

enum LABiometryType: Int { case none, touchID, faceID, opticID }
enum LAPolicy: Int { case deviceOwnerAuthenticationWithBiometrics, deviceOwnerAuthentication }

class LAContext {
    var biometryType: LABiometryType = .faceID
    var localizedReason = ""
    var localizedFallbackTitle: String?
    var localizedCancelTitle: String?
    var interactionNotAllowed = false
    var touchIDAuthenticationAllowableReuseDuration: TimeInterval = 0
    func canEvaluatePolicy(_ policy: LAPolicy, error: Any?) -> Bool { false }
    func evaluatePolicy(_ policy: LAPolicy, localizedReason: String, reply: (Bool, Error?) -> Void) {}
    func invalidate() {}
}

class CMMotionManager {
    var isDeviceMotionAvailable = false
    var isAccelerometerAvailable = false
    var isGyroAvailable = false
    var isMagnetometerAvailable = false
    var isDeviceMotionActive = false
    var deviceMotionUpdateInterval: TimeInterval = 0
    var accelerometerUpdateInterval: TimeInterval = 0
    var gyroUpdateInterval: TimeInterval = 0
    var deviceMotion: Any?
    var accelerometerData: Any?
    func startDeviceMotionUpdates() {}
    func startDeviceMotionUpdates(to queue: Any, withHandler handler: Any) {}
    func startDeviceMotionUpdates(using frame: Any, to queue: Any, withHandler handler: Any) {}
    func stopDeviceMotionUpdates() {}
    func startAccelerometerUpdates() {}
    func startAccelerometerUpdates(to queue: Any, withHandler handler: Any) {}
    func stopAccelerometerUpdates() {}
}

// Players: nothing plays, the commands of the lock screen are never sent.

extension Notification.Name {
    static let AVPlayerItemDidPlayToEndTime = Notification.Name("AVPlayerItemDidPlayToEndTimeNotification")
    static let AVPlayerItemFailedToPlayToEndTime = Notification.Name("AVPlayerItemFailedToPlayToEndTimeNotification")
    static let AVPlayerItemTimeJumped = Notification.Name("AVPlayerItemTimeJumpedNotification")
}

enum MPRemoteCommandHandlerStatus: Int { case success, noSuchContent, noActionableNowPlayingItem, deviceNotFound, commandFailed }

class MPRemoteCommand {
    var isEnabled = true
    var preferredIntervals: [Double] = []
    var supportedPlaybackRates: [Double] = []
    var isActive = false
    var localizedTitle = ""
    var localizedShortTitle = ""
    func addTarget(handler: Any) -> Any { 0 }
    func addTarget(_ target: Any, action: Any) {}
    func removeTarget(_ target: Any?) {}
}

class MPRemoteCommandCenter {
    static let _shared = MPRemoteCommandCenter()
    static func shared() -> MPRemoteCommandCenter { _shared }
    let playCommand = MPRemoteCommand()
    let pauseCommand = MPRemoteCommand()
    let stopCommand = MPRemoteCommand()
    let togglePlayPauseCommand = MPRemoteCommand()
    let nextTrackCommand = MPRemoteCommand()
    let previousTrackCommand = MPRemoteCommand()
    let skipForwardCommand = MPRemoteCommand()
    let skipBackwardCommand = MPRemoteCommand()
    let seekForwardCommand = MPRemoteCommand()
    let seekBackwardCommand = MPRemoteCommand()
    let changePlaybackPositionCommand = MPRemoteCommand()
    let changePlaybackRateCommand = MPRemoteCommand()
    let likeCommand = MPRemoteCommand()
    let dislikeCommand = MPRemoteCommand()
    let ratingCommand = MPRemoteCommand()
    let bookmarkCommand = MPRemoteCommand()
}
