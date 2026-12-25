// Interaction (ADR-0033): drag and drop, transfer types, photo picker items, scroll positions.
// The runtime makes `DropInfo` and the item providers of a drop, and reads `ScrollPosition`.

// Uniform types.

struct UTType: Hashable {
    var identifier: String
    var preferredFilenameExtension: String?

    init(_ identifier: String) { self.identifier = identifier }
    init(exportedAs identifier: String, conformingTo parent: UTType? = nil) { self.identifier = identifier }
    init(importedAs identifier: String, conformingTo parent: UTType? = nil) { self.identifier = identifier }
    init(filenameExtension: String, conformingTo parent: UTType? = nil) {
        identifier = "dyn." + filenameExtension
        preferredFilenameExtension = filenameExtension
    }
    init(mimeType: String, conformingTo parent: UTType? = nil) { identifier = "dyn." + mimeType }

    static let item = UTType("public.item")
    static let content = UTType("public.content")
    static let data = UTType("public.data")
    static let text = UTType("public.text")
    static let plainText = UTType("public.plain-text")
    static let utf8PlainText = UTType("public.utf8-plain-text")
    static let rtf = UTType("public.rtf")
    static let html = UTType("public.html")
    static let xml = UTType("public.xml")
    static let json = UTType("public.json")
    static let commaSeparatedText = UTType("public.comma-separated-values-text")
    static let sourceCode = UTType("public.source-code")
    static let swiftSource = UTType("public.swift-source")
    static let url = UTType("public.url")
    static let fileURL = UTType("public.file-url")
    static let folder = UTType("public.folder")
    static let directory = UTType("public.directory")
    static let image = UTType("public.image")
    static let png = UTType("public.png")
    static let jpeg = UTType("public.jpeg")
    static let heic = UTType("public.heic")
    static let gif = UTType("com.compuserve.gif")
    static let svg = UTType("public.svg-image")
    static let pdf = UTType("com.adobe.pdf")
    static let zip = UTType("public.zip-archive")
    static let audio = UTType("public.audio")
    static let mp3 = UTType("public.mp3")
    static let wav = UTType("com.microsoft.waveform-audio")
    static let movie = UTType("public.movie")
    static let video = UTType("public.video")
    static let mpeg4Movie = UTType("public.mpeg-4")
    static let quickTimeMovie = UTType("com.apple.quicktime-movie")
    static let contact = UTType("public.contact")
    static let calendarEvent = UTType("public.calendar-event")
    static let propertyList = UTType("com.apple.property-list")

    var description: String { identifier }
    var localizedDescription: String? { identifier }

    func conforms(to type: UTType) -> Bool {
        if self == type { return true }
        let texts = ["public.plain-text", "public.utf8-plain-text", "public.rtf", "public.html", "public.xml", "public.json", "public.comma-separated-values-text", "public.source-code", "public.swift-source"]
        let images = ["public.png", "public.jpeg", "public.heic", "com.compuserve.gif", "public.svg-image"]
        switch type.identifier {
        case "public.text": return texts.contains(identifier)
        case "public.plain-text": return identifier == "public.utf8-plain-text"
        case "public.image": return images.contains(identifier)
        case "public.url": return identifier == "public.file-url"
        case "public.item", "public.data", "public.content": return true
        default: return false
        }
    }
}

// Transfer. What a view drags is handed to the drop as it is: representations are never run.

protocol Transferable {}
protocol TransferRepresentation {}

struct CodableRepresentation: TransferRepresentation {
    init(for type: Any? = nil, contentType: UTType, encoder: Any? = nil, decoder: Any? = nil) {}
}

struct ProxyRepresentation: TransferRepresentation {
    init(exporting: Any? = nil, importing: Any? = nil) {}
}

struct DataRepresentation: TransferRepresentation {
    init(contentType: UTType, exporting: Any, importing: Any) {}
    init(exportedContentType: UTType, exporting: Any) {}
    init(importedContentType: UTType, importing: Any) {}
}

struct FileRepresentation: TransferRepresentation {
    init(contentType: UTType, shouldAttemptToOpenInPlace: Bool = false, exporting: Any, importing: Any) {}
    init(exportedContentType: UTType, exporting: Any) {}
    init(importedContentType: UTType, importing: Any) {}
}

class NSItemProvider {
    var _item: Any?
    var suggestedName: String?
    init() {}
    init(object: Any) { _item = object }
    init(item: Any?, typeIdentifier: String?) { _item = item }
    init(contentsOf url: URL) { _item = url }

    var registeredTypeIdentifiers: [String] { _item == nil ? [] : [_type.identifier] }
    var registeredContentTypes: [UTType] { _item == nil ? [] : [_type] }
    var _type: UTType {
        if _item is URL { return .url }
        if _item is Data { return .data }
        return .utf8PlainText
    }

    func hasItemConformingToTypeIdentifier(_ identifier: String) -> Bool {
        _item != nil && _type.conforms(to: UTType(identifier))
    }
    func canLoadObject(ofClass type: Any) -> Bool { _item != nil }
    @discardableResult
    func loadObject(ofClass type: Any, completionHandler: @escaping (Any?, Error?) -> Void) -> Progress? {
        completionHandler(_item, nil)
        return nil
    }
    @discardableResult
    func loadTransferable(type: Any, completionHandler: @escaping (Result<Any, Error>) -> Void) -> Progress? {
        if let item = _item { completionHandler(.success(item)) }
        return nil
    }
    func loadItem(forTypeIdentifier identifier: String, options: Any? = nil, completionHandler: ((Any?, Error?) -> Void)? = nil) {
        completionHandler?(_item, nil)
    }
    func loadItem(forTypeIdentifier identifier: String, options: Any? = nil) async throws -> Any? { _item }
    func loadDataRepresentation(forTypeIdentifier identifier: String, completionHandler: @escaping (Data?, Error?) -> Void) -> Progress? {
        completionHandler((_item as? Data) ?? (_item as? String)?.data(using: .utf8), nil)
        return nil
    }
    func registerDataRepresentation(forTypeIdentifier identifier: String, visibility: Any, loadHandler: Any) {}
    func registerObject(_ object: Any, visibility: Any) { _item = object }
}

// Drops.

enum DropOperation { case cancel, forbidden, copy, move }

struct DropProposal {
    var operation: DropOperation
    init(operation: DropOperation) { self.operation = operation }
    init(withinApplication: DropOperation, outsideApplication: DropOperation) { operation = withinApplication }
}

struct DropInfo {
    var location: CGPoint
    var _providers: [NSItemProvider]
    func hasItemsConforming(to types: [UTType]) -> Bool { !itemProviders(for: types).isEmpty }
    func itemProviders(for types: [UTType]) -> [NSItemProvider] {
        _providers.filter { p in types.contains { p.hasItemConformingToTypeIdentifier($0.identifier) } }
    }
}

protocol DropDelegate {}

extension DropDelegate {
    func validateDrop(info: DropInfo) -> Bool { true }
    func dropEntered(info: DropInfo) {}
    func dropUpdated(info: DropInfo) -> DropProposal? { nil }
    func dropExited(info: DropInfo) {}
}

// Photos: there is no library, so nothing is ever picked.

struct PhotosPickerItem: Hashable {
    var itemIdentifier: String?
    var supportedContentTypes: [UTType] = []
    init(itemIdentifier: String) { self.itemIdentifier = itemIdentifier }
    func loadTransferable(type: Any) async throws -> Any? { nil }
    @discardableResult
    func loadTransferable(type: Any, completionHandler: @escaping (Result<Any?, Error>) -> Void) -> Progress? {
        completionHandler(.success(nil))
        return nil
    }
}

// Scroll positions.

struct ScrollPosition: Hashable {
    var _serial = 0
    var _id: Any?
    var _edge: Edge?
    var _x: Double?
    var _y: Double?
    var _anchor: UnitPoint?
    var _view: Any?
    var isPositionedByUser = false

    init(idType: Any? = nil) {}
    init(id: Any, anchor: UnitPoint? = nil) { _id = id; _anchor = anchor }
    init(idType: Any? = nil, edge: Edge) { _edge = edge }
    init(idType: Any? = nil, x: Double, y: Double) { _x = x; _y = y }
    init(idType: Any? = nil, x: Double) { _x = x }
    init(idType: Any? = nil, y: Double) { _y = y }
    init(idType: Any? = nil, point: CGPoint) { _x = point.x; _y = point.y }
    init(user: Bool, view: Any?) { isPositionedByUser = user; _view = view }

    var edge: Edge? { _edge }
    var x: Double? { _x }
    var y: Double? { _y }
    var point: CGPoint? {
        guard let _x, let _y else { return nil }
        return CGPoint(x: _x, y: _y)
    }
    var viewID: Any? { _view ?? _id }
    func viewID(type: Any) -> Any? { viewID }

    mutating func _go(_ next: ScrollPosition) {
        let serial = _serial + 1
        self = next
        _serial = serial
    }
    mutating func scrollTo(id: Any, anchor: UnitPoint? = nil) { _go(ScrollPosition(id: id, anchor: anchor)) }
    mutating func scrollTo(edge: Edge) { _go(ScrollPosition(edge: edge)) }
    mutating func scrollTo(x: Double, y: Double) { _go(ScrollPosition(x: x, y: y)) }
    mutating func scrollTo(x: Double) { _go(ScrollPosition(x: x)) }
    mutating func scrollTo(y: Double) { _go(ScrollPosition(y: y)) }
    mutating func scrollTo(point: CGPoint) { _go(ScrollPosition(point: point)) }
}

// Charts: the value an `AxisMarks` content runs for (made by the runtime).

struct AxisValue {
    var _value: Any
    var index: Int
    var count: Int
    func `as`<T>(_ type: T.Type) -> T? { _value as? T }
}

// What the styles of controls receive (`makeBody(configuration:)`).

struct ToggleStyleConfiguration {
    var label: View?
    @Binding var isOn: Bool
    var isMixed: Bool = false
}

struct LabelStyleConfiguration {
    var title: View?
    var icon: View?
}

struct ProgressViewStyleConfiguration {
    var fractionCompleted: Double?
    var label: View?
    var currentValueLabel: View?
}

struct GaugeStyleConfiguration {
    var value: Double
    var label: View?
    var currentValueLabel: View?
    var minimumValueLabel: View?
    var maximumValueLabel: View?
}

struct GroupBoxStyleConfiguration {
    var label: View?
    var content: View?
}

struct LabeledContentStyleConfiguration {
    var label: View?
    var content: View?
}

struct DisclosureGroupStyleConfiguration {
    var label: View?
    var content: View?
    @Binding var isExpanded: Bool
}

struct SystemRandomNumberGenerator {
    mutating func next() -> UInt64 {
        let half = 0..<0x1_0000_0000
        return UInt64(Int.random(in: half)) << 32 | UInt64(Int.random(in: half))
    }
}
