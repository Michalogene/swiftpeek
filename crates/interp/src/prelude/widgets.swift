// WidgetKit and ActivityKit: a widget is previewed as its view, for the family and the first
// timeline entry its `#Preview` gives.

protocol TimelineEntry {}
protocol TimelineProvider {}
protocol AppIntentTimelineProvider {}
protocol IntentTimelineProvider {}

struct TimelineReloadPolicy {
    var _date: Date?
    static let atEnd = TimelineReloadPolicy()
    static let never = TimelineReloadPolicy()
    static func after(_ date: Date) -> TimelineReloadPolicy { TimelineReloadPolicy(_date: date) }
}
struct TimelineEntryRelevance {
    var score: Double
    var duration: Double = 0
}
struct Timeline<EntryType> {
    var entries: [EntryType]
    var policy: TimelineReloadPolicy
}

struct WidgetInfo {
    var kind: String
    var family: Any
}
class WidgetCenter {
    static let shared = WidgetCenter()
    func reloadAllTimelines() {}
    func reloadTimelines(ofKind kind: String) {}
    func invalidateConfigurationRecommendations() {}
    func invalidateRelevance(ofKind kind: String) {}
    func getCurrentConfigurations(_ completion: Any) {}
    func currentConfigurations() -> [WidgetInfo] { [] }
}

protocol WidgetConfiguration {}
extension WidgetConfiguration {
    func configurationDisplayName(_ name: Any) -> Self { self }
    func description(_ text: Any) -> Self { self }
    func supportedFamilies(_ families: Any) -> Self { self }
    func contentMarginsDisabled() -> Self {
        var c = self
        c._margins = false
        return c
    }
    func containerBackgroundRemovable(_ removable: Bool = true) -> Self { self }
    func disfavoredLocations(_ locations: Any, for families: Any) -> Self { self }
    func onBackgroundURLSessionEvents(matching: Any, _ urlSessionEvent: Any) -> Self { self }
    func promptsForUserConfiguration() -> Self { self }
    func supplementalActivityFamilies(_ families: Any) -> Self { self }
}

struct StaticConfiguration: WidgetConfiguration {
    var _content: Any
    var _margins = true
    init(kind: String, provider: Any, @ViewBuilder content: @escaping (Any) -> Any) { _content = content }
}
struct AppIntentConfiguration: WidgetConfiguration {
    var _content: Any
    var _margins = true
    init(kind: String, intent: Any? = nil, provider: Any, @ViewBuilder content: @escaping (Any) -> Any) { _content = content }
}
struct IntentConfiguration: WidgetConfiguration {
    var _content: Any
    var _margins = true
    init(kind: String, intent: Any, provider: Any, @ViewBuilder content: @escaping (Any) -> Any) { _content = content }
}

struct ActivityViewContext {
    var attributes: Any
    var state: Any
    var isStale = false
    var activityID = "preview"
}
struct ActivityConfiguration: WidgetConfiguration {
    var _content: Any
    var _margins = false
    init(for type: Any, @ViewBuilder content: @escaping (Any) -> Any, dynamicIsland: Any) { _content = content }
}

func _previewWidget(_ widget: Any, _ family: Any, _ entry: Any, _ attributes: Any) -> Any {
    let configuration = widget.body
    if configuration is ActivityConfiguration {
        let context = ActivityViewContext(attributes: attributes, state: entry)
        return _WidgetContainer(family: "activity", margins: false, content: configuration._content(context))
    }
    return _WidgetContainer(family: family, margins: configuration._margins, content: configuration._content(entry))
}
