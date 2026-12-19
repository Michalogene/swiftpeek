// Services of the system (ADR-0030): logging, locks, queues, notifications. There is no
// device here: a log is dropped and a lock never blocks (there is one thread). They answer what an app gets on such a device, so that its own
// handling runs.

// Logging.

struct OSLogType {
    var name: String
    static let `default` = OSLogType(name: "default")
    static let info = OSLogType(name: "info")
    static let debug = OSLogType(name: "debug")
    static let error = OSLogType(name: "error")
    static let fault = OSLogType(name: "fault")
}

class OSLog {
    static let `default` = OSLog(subsystem: "", category: "")
    static let disabled = OSLog(subsystem: "", category: "")
    init(subsystem: String, category: String) {}
    init(subsystem: String, category: Category) {}
    struct Category {
        init(_ name: String) {}
        static let pointsOfInterest = Category("PointsOfInterest")
        static let dynamicTracing = Category("DynamicTracing")
        static let dynamicStackTracing = Category("DynamicStackTracing")
    }
}

struct Logger {
    init(subsystem: String = "", category: String = "") {}
    init(_ log: Any) {}
    func log(_ message: Any) {}
    func log(level: OSLogType, _ message: Any) {}
    func trace(_ message: Any) {}
    func debug(_ message: Any) {}
    func info(_ message: Any) {}
    func notice(_ message: Any) {}
    func warning(_ message: Any) {}
    func error(_ message: Any) {}
    func critical(_ message: Any) {}
    func fault(_ message: Any) {}
}

struct OSSignpostID {
    static let exclusive = OSSignpostID(log: nil)
    static let invalid = OSSignpostID(log: nil)
    init(log: Any?) {}
    init(log: Any?, object: Any?) {}
}

enum OSSignpostType { case begin, end, event }

struct OSSignposter {
    init(subsystem: String = "", category: Any? = nil) {}
    func makeSignpostID() -> OSSignpostID { .exclusive }
    func beginInterval(_ name: Any, id: OSSignpostID = .exclusive, _ message: Any? = nil) -> Int { 0 }
    func endInterval(_ name: Any, _ state: Any, _ message: Any? = nil) {}
    func emitEvent(_ name: Any, id: OSSignpostID = .exclusive, _ message: Any? = nil) {}
    func withIntervalSignpost(_ name: Any, around task: () throws -> Any) rethrows -> Any { try task() }
}

func os_log(_ message: Any, _ arguments: Any...) {}
func os_log(_ type: OSLogType, _ message: Any, _ arguments: Any...) {}
func os_log(_ message: Any, log: OSLog, _ arguments: Any...) {}
func os_log(_ message: Any, log: OSLog, type: OSLogType, _ arguments: Any...) {}
func os_log(_ type: OSLogType, log: OSLog, _ message: Any, _ arguments: Any...) {}
func os_signpost(_ type: OSSignpostType, log: OSLog, name: Any) {}
func os_signpost(_ type: OSSignpostType, log: OSLog, name: Any, signpostID: OSSignpostID) {}
func os_signpost(_ type: OSSignpostType, log: OSLog, name: Any, signpostID: OSSignpostID, _ message: Any, _ arguments: Any...) {}
func os_signpost(_ type: OSSignpostType, log: OSLog, name: Any, _ message: Any, _ arguments: Any...) {}
func NSLog(_ format: String, _ arguments: Any...) {}

// Locks: one thread, nothing to wait for.

class NSLock {
    var name: String?
    init() {}
    func lock() {}
    func unlock() {}
    func `try`() -> Bool { true }
    func lock(before limit: Date) -> Bool { true }
    func withLock(_ body: () throws -> Any) rethrows -> Any { try body() }
}

class NSRecursiveLock: NSLock {}

class NSCondition: NSLock {
    func wait() {}
    func signal() {}
    func broadcast() {}
}

class Mutex<Value> {
    var _value: Value
    init(_ value: Value) { _value = value }
    func withLock(_ body: (inout Value) throws -> Any) rethrows -> Any { try body(&_value) }
    func withLockIfAvailable(_ body: (inout Value) throws -> Any) rethrows -> Any? { try body(&_value) }
}

class OSAllocatedUnfairLock<State> {
    var _state: State?
    init(initialState: State) { _state = initialState }
    init(uncheckedState: State) { _state = uncheckedState }
    init() { _state = nil }
    func lock() {}
    func unlock() {}
    func withLock(_ body: (inout State) throws -> Any) rethrows -> Any { try body(&_state) }
    func withLockUnchecked(_ body: (inout State) throws -> Any) rethrows -> Any { try body(&_state) }
}

struct os_unfair_lock {}
typealias os_unfair_lock_s = os_unfair_lock
func os_unfair_lock_lock(_ lock: Any) {}
func os_unfair_lock_unlock(_ lock: Any) {}

class DispatchSemaphore {
    init(value: Int) {}
    func signal() -> Int { 0 }
    func wait() {}
    func wait(timeout: Any) -> Any? { nil }
}

class DispatchGroup {
    init() {}
    func enter() {}
    func leave() {}
    func wait() {}
    func notify(queue: Any, execute work: @escaping () -> Void) {
        DispatchQueue.main.async { work() }
    }
}

class DispatchWorkItem {
    var isCancelled = false
    var _block: () -> Void
    init(qos: Any? = nil, flags: Any? = nil, block: @escaping () -> Void) { _block = block }
    func perform() { if !isCancelled { _block() } }
    func cancel() { isCancelled = true }
    func notify(queue: Any, execute work: @escaping () -> Void) {
        DispatchQueue.main.async { work() }
    }
}

struct DispatchQoS {
    enum QoSClass { case background, utility, `default`, userInitiated, userInteractive, unspecified }
    static let background = DispatchQoS()
    static let utility = DispatchQoS()
    static let `default` = DispatchQoS()
    static let userInitiated = DispatchQoS()
    static let userInteractive = DispatchQoS()
}

enum DispatchTimeInterval {
    case seconds(Int)
    case milliseconds(Int)
    case microseconds(Int)
    case nanoseconds(Int)
    case never
}

enum MainActor {
    static func run(_ body: () throws -> Any) rethrows -> Any { try body() }
    static func run(resultType: Any, body: () throws -> Any) rethrows -> Any { try body() }
    static func assumeIsolated(_ body: () throws -> Any) rethrows -> Any { try body() }
}

class OperationQueue {
    static let main = OperationQueue()
    var maxConcurrentOperationCount = -1
    var qualityOfService: Any?
    var name: String?
    var isSuspended = false
    var underlyingQueue: Any?
    init() {}
    func addOperation(_ block: @escaping () -> Void) { DispatchQueue.main.async { block() } }
    func cancelAllOperations() {}
}

class RunLoop {
    enum Mode { case common, `default`, tracking }
    static let main = RunLoop()
    static let current = RunLoop()
    func run() {}
}

// `Timer`: a single shot runs in the virtual time; a repeating one waits for Combine (its first
// frame is what a preview shows).
class Timer {
    var isValid = true
    var tolerance: TimeInterval = 0
    var timeInterval: TimeInterval = 0
    var fireDate = Date()
    var userInfo: Any?
    var _block: ((Any) -> Void)?
    init(timeInterval: TimeInterval, repeats: Bool, block: @escaping (Any) -> Void) {
        self.timeInterval = timeInterval
        _block = block
    }
    func fire() { if isValid { _block?(self) } }
    func invalidate() { isValid = false }
    static func scheduledTimer(withTimeInterval interval: TimeInterval, repeats: Bool, block: @escaping (Any) -> Void) -> Timer {
        let timer = Timer(timeInterval: interval, repeats: repeats, block: block)
        if !repeats {
            DispatchQueue.main.asyncAfter(deadline: .now() + interval) { timer.fire() }
        }
        return timer
    }
    static func publish(every interval: TimeInterval, tolerance: TimeInterval? = nil, on runLoop: RunLoop, in mode: RunLoop.Mode) -> Any {
        _SilentPublisher()
    }
}

// A publisher that sends nothing.
struct _SilentPublisher {
    func autoconnect() -> Any { self }
    func connect() -> Any { self }
    func cancel() {}
    func map(_ transform: Any) -> Any { self }
    func compactMap(_ transform: Any) -> Any { self }
    func filter(_ isIncluded: Any) -> Any { self }
    func receive(on scheduler: Any) -> Any { self }
    func debounce(for time: Any, scheduler: Any) -> Any { self }
    func throttle(for time: Any, scheduler: Any, latest: Bool) -> Any { self }
    func merge(with other: Any) -> Any { self }
    func removeDuplicates() -> Any { self }
    func prepend(_ value: Any) -> Any { self }
    func first() -> Any { self }
    func eraseToAnyPublisher() -> Any { self }
    func sink(receiveValue: Any) -> Any { self }
    func sink(receiveCompletion: Any, receiveValue: Any) -> Any { self }
    func assign(to keyPath: Any, on object: Any) -> Any { self }
    func store(in set: Any) {}
}

// Notifications.

struct Notification {
    struct Name: Hashable {
        var rawValue: String
        init(_ rawValue: String) { self.rawValue = rawValue }
        init(rawValue: String) { self.rawValue = rawValue }
    }
    var name: Name
    var object: Any?
    var userInfo: [AnyHashable: Any]?
    init(name: Name, object: Any? = nil, userInfo: [AnyHashable: Any]? = nil) {
        self.name = name
        self.object = object
        self.userInfo = userInfo
    }
}

typealias NSNotification = Notification

class _Observer {
    var name: Notification.Name?
    var block: (Any) -> Void
    init(_ name: Notification.Name?, _ block: @escaping (Any) -> Void) {
        self.name = name
        self.block = block
    }
}

class NotificationCenter {
    static let `default` = NotificationCenter()
    var _observers: [_Observer] = []
    init() {}

    func post(name: Notification.Name, object: Any?, userInfo: [AnyHashable: Any]? = nil) {
        post(Notification(name: name, object: object, userInfo: userInfo))
    }
    func post(_ notification: Notification) {
        for observer in _observers where observer.name == nil || observer.name == notification.name {
            observer.block(notification)
        }
    }
    func addObserver(forName name: Notification.Name?, object: Any?, queue: Any?, using block: @escaping (Any) -> Void) -> Any {
        let observer = _Observer(name, block)
        _observers.append(observer)
        return observer
    }
    func addObserver(_ observer: Any, selector: Any, name: Notification.Name?, object: Any?) {}
    func removeObserver(_ observer: Any) {
        _observers.removeAll { $0 === observer }
    }
    func removeObserver(_ observer: Any, name: Notification.Name?, object: Any?) {
        removeObserver(observer)
    }
    func publisher(for name: Notification.Name, object: Any? = nil) -> Any { _SilentPublisher() }
    func notifications(named name: Notification.Name, object: Any? = nil) -> Any { [] }
}
