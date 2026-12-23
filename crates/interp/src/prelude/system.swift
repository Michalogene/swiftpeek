// Objective-C values, files, process and network (ADR-0030): the disk is empty and the network
// is off.

// Objective-C values.

struct ObjCBool {
    var boolValue: Bool
    init(_ value: Bool) { boolValue = value }
}

class NSObject: Hashable {
    init() {}
    static func == (lhs: NSObject, rhs: NSObject) -> Bool { lhs === rhs }
    static func description() -> String { String(describing: self) }
}

// The `null` of a JSON object.
class NSNull: NSObject {
    static let _shared = NSNull()
    static func == (lhs: NSNull, rhs: NSNull) -> Bool { true }
}

let NSLocalizedDescriptionKey = "NSLocalizedDescription"
let NSLocalizedFailureReasonErrorKey = "NSLocalizedFailureReason"
let NSLocalizedRecoverySuggestionErrorKey = "NSLocalizedRecoverySuggestion"
let NSUnderlyingErrorKey = "NSUnderlyingError"
let NSCocoaErrorDomain = "NSCocoaErrorDomain"
let NSURLErrorDomain = "NSURLErrorDomain"

struct NSError: Error {
    var domain: String
    var code: Int
    var userInfo: [String: Any] = [:]
    init(domain: String, code: Int, userInfo: [String: Any]? = nil) {
        self.domain = domain
        self.code = code
        self.userInfo = userInfo ?? [:]
    }
    var errorDescription: String? {
        (userInfo["NSLocalizedDescription"] as? String)
            ?? "The operation couldn’t be completed. (\(domain) error \(code).)"
    }
}

struct CocoaError: Error {
    enum Code { case fileNoSuchFile, fileReadNoSuchFile, fileReadUnknown, fileReadCorruptFile, fileWriteUnknown, userCancelled }
    var code: Code
    var _file: String = ""
    init(_ code: Code) { self.code = code }
    var errorDescription: String? {
        "The file “\(_file)” couldn’t be opened because there is no such file."
    }
}

func _missingFile(_ name: String) -> CocoaError {
    var error = CocoaError(.fileReadNoSuchFile)
    error._file = name
    return error
}

class NSCache<KeyType, ObjectType> {
    var countLimit = 0
    var totalCostLimit = 0
    var name = ""
    var _store: [AnyHashable: Any] = [:]
    init() {}
    func object(forKey key: Any) -> Any? { _store[key] }
    func setObject(_ object: Any, forKey key: Any) { _store[key] = object }
    func setObject(_ object: Any, forKey key: Any, cost: Int) { _store[key] = object }
    func removeObject(forKey key: Any) { _store.removeValue(forKey: key) }
    func removeAllObjects() { _store = [:] }
}

extension Result {
    init(catching body: () throws -> Success) {
        do {
            self = .success(try body())
        } catch {
            self = .failure(error)
        }
    }
}

// Settings: what is written is read back, in memory.

class UserDefaults {
    static let standard = UserDefaults()
    var _store: [String: Any] = [:]
    var _registered: [String: Any] = [:]

    init() {}
    init?(suiteName: String?) {}

    func object(forKey key: String) -> Any? { _store[key] ?? _registered[key] }
    func value(forKey key: String) -> Any? { object(forKey: key) }
    func string(forKey key: String) -> String? { object(forKey: key) as? String }
    func integer(forKey key: String) -> Int { object(forKey: key) as? Int ?? 0 }
    func double(forKey key: String) -> Double {
        let value = object(forKey: key)
        return value as? Double ?? Double(value as? Int ?? 0)
    }
    func float(forKey key: String) -> Float { double(forKey: key) }
    func bool(forKey key: String) -> Bool { object(forKey: key) as? Bool ?? false }
    func array(forKey key: String) -> [Any]? { object(forKey: key) as? [Any] }
    func stringArray(forKey key: String) -> [String]? { object(forKey: key) as? [String] }
    func dictionary(forKey key: String) -> [String: Any]? { object(forKey: key) as? [String: Any] }
    func data(forKey key: String) -> Data? { object(forKey: key) as? Data }
    func url(forKey key: String) -> URL? { object(forKey: key) as? URL }
    func set(_ value: Any?, forKey key: String) {
        if value == nil { _store.removeValue(forKey: key) } else { _store[key] = value }
    }
    func setValue(_ value: Any?, forKey key: String) { set(value, forKey: key) }
    func removeObject(forKey key: String) { _store.removeValue(forKey: key) }
    func register(defaults: [String: Any]) {
        for (key, value) in defaults { _registered[key] = value }
    }
    func dictionaryRepresentation() -> [String: Any] { _store }
    func synchronize() -> Bool { true }
    func addSuite(named: String) {}
    func removeSuite(named: String) {}
    func removePersistentDomain(forName: String) { _store = [:] }
}

// Files: only the resources of the bundle exist, read only.

class FileManager {
    enum SearchPathDirectory {
        case documentDirectory, cachesDirectory, applicationSupportDirectory, libraryDirectory, downloadsDirectory
        case picturesDirectory, moviesDirectory, musicDirectory, desktopDirectory, itemReplacementDirectory
    }
    struct SearchPathDomainMask: OptionSet {
        let rawValue: Int
        static let userDomainMask = SearchPathDomainMask(rawValue: 1)
        static let localDomainMask = SearchPathDomainMask(rawValue: 2)
        static let allDomainsMask = SearchPathDomainMask(rawValue: 65535)
    }
    static let `default` = FileManager()
    var temporaryDirectory: URL { URL(fileURLWithPath: "/SwiftPeek/tmp") }
    var homeDirectoryForCurrentUser: URL { URL(fileURLWithPath: "/SwiftPeek") }
    var currentDirectoryPath: String { "/SwiftPeek" }
    var ubiquityIdentityToken: Any? { nil }
    init() {}

    func urls(for directory: SearchPathDirectory, in mask: SearchPathDomainMask) -> [URL] {
        [_folder(directory)]
    }
    func url(for directory: SearchPathDirectory, in mask: SearchPathDomainMask, appropriateFor url: URL?, create: Bool) throws -> URL {
        _folder(directory)
    }
    func _folder(_ directory: SearchPathDirectory) -> URL {
        switch directory {
        case .documentDirectory: return URL(fileURLWithPath: "/SwiftPeek/Documents")
        case .cachesDirectory: return URL(fileURLWithPath: "/SwiftPeek/Library/Caches")
        default: return URL(fileURLWithPath: "/SwiftPeek/Library")
        }
    }
    func containerURL(forSecurityApplicationGroupIdentifier id: String) -> URL? {
        URL(fileURLWithPath: "/SwiftPeek/Shared")
    }
    func url(forUbiquityContainerIdentifier id: String?) -> URL? { nil }
    func contents(atPath path: String) -> Data? { _resourceData(path) }
    func fileExists(atPath path: String) -> Bool { _resourceData(path) != nil }
    func fileExists(atPath path: String, isDirectory: Any?) -> Bool { _resourceData(path) != nil }
    func isReadableFile(atPath path: String) -> Bool { _resourceData(path) != nil }
    func contentsOfDirectory(atPath path: String) throws -> [String] { [] }
    func contentsOfDirectory(at url: URL, includingPropertiesForKeys keys: Any?, options: Any? = nil) throws -> [URL] { [] }
    func enumerator(at url: URL, includingPropertiesForKeys keys: Any?) -> Any? { nil }
    func attributesOfItem(atPath path: String) throws -> [AnyHashable: Any] { [:] }
    func createDirectory(at url: URL, withIntermediateDirectories: Bool, attributes: Any? = nil) throws {}
    func createDirectory(atPath path: String, withIntermediateDirectories: Bool, attributes: Any? = nil) throws {}
    func createFile(atPath path: String, contents: Data?, attributes: Any? = nil) -> Bool { true }
    func removeItem(at url: URL) throws {}
    func removeItem(atPath path: String) throws {}
    func copyItem(at source: URL, to target: URL) throws {}
    func moveItem(at source: URL, to target: URL) throws {}
}

let NSNotFound = Int.max
let NSEC_PER_SEC = 1_000_000_000
let NSEC_PER_MSEC = 1_000_000
let NSEC_PER_USEC = 1_000
let kCFBooleanTrue = true
let kCFBooleanFalse = false
let kCFBundleNameKey = "CFBundleName"
let kCFBundleVersionKey = "CFBundleVersion"

func NSHomeDirectory() -> String { "/SwiftPeek" }
func NSTemporaryDirectory() -> String { "/SwiftPeek/tmp/" }
func NSSearchPathForDirectoriesInDomains(_ directory: FileManager.SearchPathDirectory, _ mask: FileManager.SearchPathDomainMask, _ expand: Bool) -> [String] {
    [FileManager.default._folder(directory).path]
}

class Thread {
    static let main = Thread()
    static var current: Thread { main }
    static var isMainThread: Bool { true }
    static var callStackSymbols: [String] { [] }
    var isMainThread: Bool { true }
    var name: String? = nil
    var threadDictionary: [String: Any] = [:]
    static func sleep(forTimeInterval seconds: Double) {}
}

class ProcessInfo {
    struct OperatingSystemVersion {
        var majorVersion: Int
        var minorVersion: Int
        var patchVersion: Int
    }
    enum ThermalState { case nominal, fair, serious, critical }
    static let processInfo = ProcessInfo()
    var environment: [String: String] = ["XCODE_RUNNING_FOR_PREVIEWS": "1"]
    var arguments: [String] = ["Preview"]
    var processName = "Preview"
    var processIdentifier = 1
    var globallyUniqueString = "00000000-0000-4000-8000-000000000000"
    var isLowPowerModeEnabled = false
    var isMacCatalystApp = false
    var isiOSAppOnMac = false
    var thermalState: ThermalState = .nominal
    var physicalMemory = 8589934592
    var processorCount = 6
    var activeProcessorCount = 6
    var systemUptime: TimeInterval { Date().timeIntervalSinceReferenceDate }
    var operatingSystemVersion = OperatingSystemVersion(majorVersion: 18, minorVersion: 0, patchVersion: 0)
    var operatingSystemVersionString = "Version 18.0"
    func isOperatingSystemAtLeast(_ version: OperatingSystemVersion) -> Bool { version.majorVersion <= 18 }
}

// Network: there is none, every request fails like on a device in airplane mode.

struct URLError: Error {
    enum Code {
        case notConnectedToInternet, badURL, badServerResponse, timedOut, cancelled, cannotFindHost, cannotConnectToHost
        case networkConnectionLost, unsupportedURL, resourceUnavailable, userAuthenticationRequired, unknown
        case cannotParseResponse, cannotDecodeContentData, cannotDecodeRawData, zeroByteResource, dataNotAllowed
        case secureConnectionFailed, fileDoesNotExist, noPermissionsToReadFile, httpTooManyRedirects, badResponse
    }
    var code: Code
    var userInfo: [String: Any] = [:]
    var failingURL: URL?
    init(_ code: Code, userInfo: [String: Any] = [:]) {
        self.code = code
        self.userInfo = userInfo
    }
    static let notConnectedToInternet = Code.notConnectedToInternet
    static let badURL = Code.badURL
    static let badServerResponse = Code.badServerResponse
    static let timedOut = Code.timedOut
    static let cancelled = Code.cancelled
    var errorDescription: String? {
        switch code {
        case .notConnectedToInternet: return "The Internet connection appears to be offline."
        case .timedOut: return "The request timed out."
        case .cancelled: return "cancelled"
        case .badURL: return "bad URL"
        default: return "The operation couldn’t be completed. (NSURLErrorDomain error -1.)"
        }
    }
}

func _offline() -> URLError { URLError(.notConnectedToInternet) }

struct URLRequest: Hashable {
    enum CachePolicy: UInt {
        case useProtocolCachePolicy, reloadIgnoringLocalCacheData, returnCacheDataElseLoad
        case returnCacheDataDontLoad, reloadIgnoringLocalAndRemoteCacheData, reloadRevalidatingCacheData
    }
    var url: URL?
    var httpMethod: String? = "GET"
    var httpBody: Data?
    var allHTTPHeaderFields: [String: String]? = [:]
    var cachePolicy: CachePolicy = .useProtocolCachePolicy
    var timeoutInterval: TimeInterval = 60
    var httpBodyStream: Any?
    var mainDocumentURL: URL?
    var allowsCellularAccess = true
    var allowsExpensiveNetworkAccess = true
    var allowsConstrainedNetworkAccess = true
    var httpShouldHandleCookies = true
    var httpShouldUsePipelining = false
    init(url: URL, cachePolicy: CachePolicy = .useProtocolCachePolicy, timeoutInterval: TimeInterval = 60) {
        self.url = url
        self.cachePolicy = cachePolicy
        self.timeoutInterval = timeoutInterval
    }
    mutating func setValue(_ value: String?, forHTTPHeaderField field: String) { allHTTPHeaderFields?[field] = value }
    mutating func addValue(_ value: String, forHTTPHeaderField field: String) { allHTTPHeaderFields?[field] = value }
    func value(forHTTPHeaderField field: String) -> String? { allHTTPHeaderFields?[field] }
}

class URLResponse {
    var url: URL?
    var mimeType: String?
    var expectedContentLength: Int = -1
    var suggestedFilename: String?
    init() {}
}

class HTTPURLResponse: URLResponse {
    var statusCode: Int = 200
    var allHeaderFields: [AnyHashable: Any] = [:]
    init?(url: URL, statusCode: Int, httpVersion: String?, headerFields: [String: String]?) {
        super.init()
        self.url = url
        self.statusCode = statusCode
        self.allHeaderFields = headerFields ?? [:]
    }
    static func localizedString(forStatusCode code: Int) -> String { code == 200 ? "no error" : "error \(code)" }
}

class URLCache {
    static var shared = URLCache()
    init() {}
    init(memoryCapacity: Int, diskCapacity: Int, diskPath: String? = nil) {}
    init(memoryCapacity: Int, diskCapacity: Int, directory: URL?) {}
    func cachedResponse(for request: URLRequest) -> Any? { nil }
    func storeCachedResponse(_ response: Any, for request: URLRequest) {}
    func removeAllCachedResponses() {}
}

class URLSessionConfiguration {
    static var `default`: URLSessionConfiguration { URLSessionConfiguration() }
    static var ephemeral: URLSessionConfiguration { URLSessionConfiguration() }
    static func background(withIdentifier id: String) -> URLSessionConfiguration { URLSessionConfiguration() }
    var timeoutIntervalForRequest: TimeInterval = 60
    var timeoutIntervalForResource: TimeInterval = 604800
    var httpAdditionalHeaders: [AnyHashable: Any]?
    var waitsForConnectivity = false
    var allowsCellularAccess = true
    var httpMaximumConnectionsPerHost = 6
    var requestCachePolicy: URLRequest.CachePolicy = .useProtocolCachePolicy
    var urlCache: URLCache?
    var protocolClasses: [Any]?
    var httpCookieStorage: Any?
    var httpShouldSetCookies = true
}

class Progress {
    var totalUnitCount: Int
    var completedUnitCount = 0
    var isCancelled = false
    var isPaused = false
    var localizedDescription: String?
    init(totalUnitCount: Int = 0) { self.totalUnitCount = totalUnitCount }
    var fractionCompleted: Double { totalUnitCount > 0 ? Double(completedUnitCount) / Double(totalUnitCount) : 0 }
    var isFinished: Bool { totalUnitCount > 0 && completedUnitCount >= totalUnitCount }
    func cancel() { isCancelled = true }
}

class URLSessionTask {
    enum State { case running, suspended, canceling, completed }
    var state: State = .suspended
    var taskIdentifier = 0
    var taskDescription: String?
    var originalRequest: URLRequest?
    var currentRequest: URLRequest?
    var response: URLResponse?
    var error: Error?
    var priority: Float = 0.5
    var countOfBytesReceived = 0
    var countOfBytesSent = 0
    var countOfBytesExpectedToReceive = 0
    var countOfBytesExpectedToSend = 0
    var progress = Progress(totalUnitCount: 1)
    static let defaultPriority: Float = 0.5
    static let lowPriority: Float = 0.25
    static let highPriority: Float = 0.75
    var _done: (Any?, Any?, Any?) -> Void
    init(_ request: Any? = nil, _ done: @escaping (Any?, Any?, Any?) -> Void) {
        _done = done
        if let url = request as? URL { originalRequest = URLRequest(url: url) }
        if let request = request as? URLRequest { originalRequest = request }
        currentRequest = originalRequest
    }
    // Key-value coding on the read-only properties, as test doubles do.
    func setValue(_ value: Any?, forKey key: String) {
        switch key {
        case "originalRequest": originalRequest = value as? URLRequest
        case "currentRequest": currentRequest = value as? URLRequest
        case "response": response = value as? URLResponse
        case "error": error = value as? Error
        case "taskDescription": taskDescription = value as? String
        default: break
        }
    }
    func resume() {
        state = .completed
        DispatchQueue.main.async { self._done(nil, nil, _offline()) }
    }
    func cancel() { state = .canceling }
    func suspend() {}
}

typealias URLSessionDataTask = URLSessionTask
typealias URLSessionDownloadTask = URLSessionTask
typealias URLSessionUploadTask = URLSessionTask

class URLSessionTaskMetrics {
    enum ResourceFetchType: Int { case unknown, networkLoad, serverPush, localCache }
    var taskInterval = DateInterval(start: Date(), duration: 0)
    var redirectCount = 0
    var transactionMetrics: [URLSessionTaskTransactionMetrics] = []
}

class URLSessionTaskTransactionMetrics {
    var request = URLRequest(url: URL(string: "about:blank")!)
    var response: URLResponse?
    var fetchStartDate: Date?
    var domainLookupStartDate: Date?
    var domainLookupEndDate: Date?
    var connectStartDate: Date?
    var secureConnectionStartDate: Date?
    var secureConnectionEndDate: Date?
    var connectEndDate: Date?
    var requestStartDate: Date?
    var requestEndDate: Date?
    var responseStartDate: Date?
    var responseEndDate: Date?
    var networkProtocolName: String?
    var isProxyConnection = false
    var isReusedConnection = false
    var resourceFetchType: URLSessionTaskMetrics.ResourceFetchType = .networkLoad
}

class URLSession {
    static let shared = URLSession()
    var configuration = URLSessionConfiguration()
    init() {}
    init(configuration: URLSessionConfiguration, delegate: Any? = nil, delegateQueue: Any? = nil) {
        self.configuration = configuration
    }
    func data(from url: URL, delegate: Any? = nil) async throws -> (Data, URLResponse) { throw _offline() }
    func data(for request: URLRequest, delegate: Any? = nil) async throws -> (Data, URLResponse) { throw _offline() }
    func download(from url: URL, delegate: Any? = nil) async throws -> (URL, URLResponse) { throw _offline() }
    func download(for request: URLRequest, delegate: Any? = nil) async throws -> (URL, URLResponse) { throw _offline() }
    func upload(for request: URLRequest, from data: Data, delegate: Any? = nil) async throws -> (Data, URLResponse) { throw _offline() }
    func bytes(from url: URL, delegate: Any? = nil) async throws -> (Any, URLResponse) { throw _offline() }
    func dataTask(with request: Any, completionHandler: @escaping (Any?, Any?, Any?) -> Void) -> URLSessionTask {
        URLSessionTask(request, completionHandler)
    }
    func dataTask(with request: Any) -> URLSessionTask { URLSessionTask(request) { _, _, _ in } }
    func downloadTask(with request: Any, completionHandler: @escaping (Any?, Any?, Any?) -> Void) -> URLSessionTask {
        URLSessionTask(request, completionHandler)
    }
    func downloadTask(with request: Any) -> URLSessionTask { URLSessionTask(request) { _, _, _ in } }
    func uploadTask(with request: Any, from data: Data?, completionHandler: @escaping (Any?, Any?, Any?) -> Void) -> URLSessionTask {
        URLSessionTask(request, completionHandler)
    }
    func uploadTask(with request: Any, from data: Data) -> URLSessionTask { URLSessionTask(request) { _, _, _ in } }
    func uploadTask(with request: Any, fromFile url: URL) -> URLSessionTask { URLSessionTask(request) { _, _, _ in } }
    func dataTaskPublisher(for request: Any) -> AnyPublisher {
        AnyPublisher { down in _on(nil) { down.fail(_offline()) } }
    }
    func invalidateAndCancel() {}
    func finishTasksAndInvalidate() {}
}

struct URLQueryItem: Hashable {
    var name: String
    var value: String?
    init(name: String, value: String?) {
        self.name = name
        self.value = value
    }
}

struct URLComponents: Hashable {
    var scheme: String?
    var host: String?
    var port: Int?
    var user: String?
    var password: String?
    var path: String = ""
    var fragment: String?
    var queryItems: [URLQueryItem]?

    init() {}
    init?(string: String) {
        guard let url = URL(string: string) else { return nil }
        _read(url)
    }
    init?(url: URL, resolvingAgainstBaseURL: Bool) {
        _read(url)
    }
    mutating func _read(_ url: URL) {
        scheme = url.scheme
        host = url.host
        port = url.port
        path = url.path
        fragment = url.fragment
        if let query = url.query {
            queryItems = query.components(separatedBy: "&").map { pair in
                let parts = pair.components(separatedBy: "=")
                return URLQueryItem(
                    name: parts[0].removingPercentEncoding ?? parts[0],
                    value: parts.count > 1 ? (parts[1].removingPercentEncoding ?? parts[1]) : nil
                )
            }
        }
    }
    var query: String? {
        get {
            queryItems?.map { item in
                let name = item.name.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? ""
                guard let value = item.value else { return name }
                let text = value.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? ""
                return name + "=" + text.replacingOccurrences(of: "&", with: "%26")
            }.joined(separator: "&")
        }
        set {
            queryItems = newValue?.components(separatedBy: "&").map { pair in
                let parts = pair.components(separatedBy: "=")
                return URLQueryItem(name: parts[0], value: parts.count > 1 ? parts[1] : nil)
            }
        }
    }
    var percentEncodedQuery: String? { query }
    var percentEncodedPath: String { path }
    var string: String? {
        var text = ""
        if let scheme { text += scheme + ":" }
        if let host { text += "//" + host }
        if let port { text += ":\(port)" }
        text += path.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? path
        if let query { text += "?" + query }
        if let fragment { text += "#" + fragment }
        return text
    }
    var url: URL? { URL(string: string ?? "") }
}

extension URL {
    static var documentsDirectory: URL { URL(fileURLWithPath: "/SwiftPeek/Documents") }
    static var libraryDirectory: URL { URL(fileURLWithPath: "/SwiftPeek/Library") }
    static var cachesDirectory: URL { URL(fileURLWithPath: "/SwiftPeek/Library/Caches") }
    static var applicationSupportDirectory: URL { URL(fileURLWithPath: "/SwiftPeek/Library/Application Support") }
    static var downloadsDirectory: URL { URL(fileURLWithPath: "/SwiftPeek/Downloads") }
    static var homeDirectory: URL { URL(fileURLWithPath: "/SwiftPeek") }
    static var temporaryDirectory: URL { URL(fileURLWithPath: "/SwiftPeek/tmp") }
}
