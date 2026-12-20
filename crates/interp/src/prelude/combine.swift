// Combine (ADR-0031). A publisher pushes its values into a `_Sink`; every operator is a closure
// that links a new sink to its upstream. There is no back-pressure: every demand is unlimited.
// A scheduler is the queue of the virtual time, so a delay never waits.

enum Subscribers {
    enum Completion<Failure> { case finished, failure(Failure) }
    struct Demand: Equatable {
        var max: Int?
        static let unlimited = Demand(max: nil)
        static let none = Demand(max: 0)
        static func max(_ value: Int) -> Demand { Demand(max: value) }
    }
}

protocol Cancellable { func cancel() }
extension Cancellable {
    func store(in set: inout Any) {
        let item = self is AnyCancellable ? self : AnyCancellable(self)
        if let list = set as? [Any] { set = list + [item] } else { set.insert(item) }
    }
}

protocol Subscription: Cancellable { func request(_ demand: Subscribers.Demand) }
protocol Subscriber {}
protocol Scheduler {}
typealias CustomCombineIdentifierConvertible = Cancellable

struct ImmediateScheduler: Scheduler { static let shared = ImmediateScheduler() }

final class AnyCancellable: Cancellable, Hashable {
    var _cancel: (() -> Void)?
    init(_ canceller: Any) {
        if let canceller = canceller as? Cancellable { _cancel = { canceller.cancel() } } else { _cancel = canceller }
    }
    func cancel() {
        let cancel = _cancel
        _cancel = nil
        cancel?()
    }
}

// Where values go: the end of a chain, or one operator on the way.
final class _Sink: Subscriber, Subscription {
    var _next: (Any) -> Void
    var _finish: (Any) -> Void
    var _done = false
    var _cleanups: [() -> Void] = []
    init(_ next: @escaping (Any) -> Void, _ finish: @escaping (Any) -> Void) {
        _next = next
        _finish = finish
    }
    func send(_ value: Any) { if !_done { _next(value) } }
    func end(_ completion: Any) {
        if _done { return }
        cancel()
        _finish(completion)
    }
    func fail(_ error: Any) { end(Subscribers.Completion.failure(error)) }
    func finish() { end(Subscribers.Completion.finished) }
    func cancel() {
        _done = true
        let cleanups = _cleanups
        _cleanups = []
        for cleanup in cleanups { cleanup() }
    }
    func onEnd(_ cleanup: @escaping () -> Void) {
        if _done { cleanup() } else { _cleanups.append(cleanup) }
    }
    func request(_ demand: Subscribers.Demand) {}
    func receive(_ value: Any) -> Subscribers.Demand {
        send(value)
        return .unlimited
    }
    func receive() -> Subscribers.Demand { receive(()) }
    func receive(completion: Subscribers.Completion) { end(completion) }
    func receive(subscription: Any) {
        onEnd { subscription.cancel() }
        subscription.request(.unlimited)
    }
}

func _seconds(_ time: Any) -> Double {
    if let time = time as? DispatchTimeInterval {
        switch time {
        case .seconds(let n): return Double(n)
        case .milliseconds(let n): return Double(n) / 1_000
        case .microseconds(let n): return Double(n) / 1_000_000
        case .nanoseconds(let n): return Double(n) / 1_000_000_000
        case .never: return .infinity
        }
    }
    return Double(time)
}

func _on(_ scheduler: Any?, after time: Double = 0, _ work: @escaping () -> Void) {
    if scheduler is ImmediateScheduler { work() } else { DispatchQueue.main.asyncAfter(deadline: .now() + time) { work() } }
}

func _tuple(_ v: [Any]) -> Any {
    switch v.count {
    case 2: return (v[0], v[1])
    case 3: return (v[0], v[1], v[2])
    case 4: return (v[0], v[1], v[2], v[3])
    default: return v
    }
}

func _apply(_ transform: Any, _ v: [Any]) -> Any {
    switch v.count {
    case 2: return transform(v[0], v[1])
    case 3: return transform(v[0], v[1], v[2])
    default: return transform(v[0], v[1], v[2], v[3])
    }
}

enum Publishers {
    static func MergeMany(_ sources: Any...) -> AnyPublisher {
        let all = sources.count == 1 && !(sources[0] is Publisher) ? Array(sources[0]) : sources
        return AnyPublisher { down in _sequence(all)._flat(latest: false)._attach(down) }
    }
    static func Merge(_ sources: Any...) -> AnyPublisher { MergeMany(sources) }
    static func Merge3(_ sources: Any...) -> AnyPublisher { MergeMany(sources) }
    static func Merge4(_ sources: Any...) -> AnyPublisher { MergeMany(sources) }
    static func Merge5(_ sources: Any...) -> AnyPublisher { MergeMany(sources) }
    static func CombineLatest(_ sources: Any...) -> AnyPublisher { _combined(sources, nil) }
    static func CombineLatest3(_ sources: Any...) -> AnyPublisher { _combined(sources, nil) }
    static func CombineLatest4(_ sources: Any...) -> AnyPublisher { _combined(sources, nil) }
    static func Zip(_ sources: Any...) -> AnyPublisher { _zipped(sources, nil) }
    static func Zip3(_ sources: Any...) -> AnyPublisher { _zipped(sources, nil) }
    static func Zip4(_ sources: Any...) -> AnyPublisher { _zipped(sources, nil) }
    static func Sequence(sequence: Any) -> AnyPublisher { _sequence(sequence) }
}

extension Result {
    var publisher: AnyPublisher {
        switch self {
        case .success(let value): return AnyPublisher(Just(value))
        case .failure(let error): return AnyPublisher(Fail(error: error))
        }
    }
}

extension Sequence {
    var publisher: AnyPublisher { _sequence(self) }
}

// Sources.

struct Just<Output>: Publisher {
    var output: Output
    init(_ output: Output) { self.output = output }
    func _attach(_ sink: _Sink) {
        sink.send(output)
        sink.finish()
    }
}

struct Empty<Output, Failure>: Publisher {
    var completeImmediately = true
    init(completeImmediately: Bool = true) { self.completeImmediately = completeImmediately }
    init(completeImmediately: Bool = true, outputType: Any, failureType: Any) { self.completeImmediately = completeImmediately }
    func _attach(_ sink: _Sink) { if completeImmediately { sink.finish() } }
}

struct Fail<Output, Failure>: Publisher {
    var error: Failure
    init(error: Failure) { self.error = error }
    init(outputType: Any, failure: Failure) { error = failure }
    func _attach(_ sink: _Sink) { sink.fail(error) }
}

struct Deferred<DeferredPublisher>: Publisher {
    var createPublisher: () -> Any
    init(createPublisher: @escaping () -> Any) { self.createPublisher = createPublisher }
    func _attach(_ sink: _Sink) { createPublisher()._attach(sink) }
}

final class Future<Output, Failure>: Publisher {
    typealias Promise = (Result<Output, Failure>) -> Void
    let _subject = CurrentValueSubject(nil)
    init(_ attemptToFulfill: @escaping (@escaping (Any) -> Void) -> Void) {
        attemptToFulfill { result in
            switch result {
            case .success(let value): _subject.send([value])
            case .failure(let error): _subject.send(completion: .failure(error))
            }
        }
    }
    func _attach(_ sink: _Sink) { _subject.compactMap { $0 }.prefix(1).map { $0[0] }._attach(sink) }
}

protocol Subject: Publisher {}

class _Subject: Subject {
    var _sinks: [_Sink] = []
    var _completion: Any?
    func _attach(_ sink: _Sink) {
        if let completion = _completion { return sink.end(completion) }
        _sinks.append(sink)
        sink.onEnd { _sinks.removeAll { $0 === sink } }
    }
    func send(_ value: Any) { if _completion == nil { for sink in _sinks { sink.send(value) } } }
    func send() { send(()) }
    func send(completion: Subscribers.Completion) {
        if _completion != nil { return }
        _completion = completion
        for sink in _sinks { sink.end(completion) }
    }
    func send(subscription: Any) { subscription.request(.unlimited) }
}

class PassthroughSubject<Output, Failure>: _Subject {
    init() {}
}

typealias ObservableObjectPublisher = PassthroughSubject

class CurrentValueSubject<Output, Failure>: _Subject {
    var _value: Output
    init(_ value: Output) { _value = value }
    var value: Output {
        get { _value }
        set { send(newValue) }
    }
    func send(_ value: Output) {
        if _completion != nil { return }
        _value = value
        super.send(value)
    }
    func _attach(_ sink: _Sink) {
        if _completion == nil { sink.send(_value) }
        if !sink._done { super._attach(sink) }
    }
}

// `$name` of a `@Published` property: the current value, then each new one before it is stored.
final class _Published: _Subject {
    var _owner: Any
    var _keyPath: Any
    init(_ owner: Any, _ keyPath: Any) {
        _owner = owner
        _keyPath = keyPath
    }
    func _assign(_ value: Any) { _owner[keyPath: _keyPath] = value }
    func _attach(_ sink: _Sink) {
        sink.send(_owner[keyPath: _keyPath])
        if !sink._done { super._attach(sink) }
    }
}

final class _Multicast: ConnectablePublisher {
    let _upstream: Any
    let _subject: Any
    var _connection: AnyCancellable?
    var _users = 0
    init(_ upstream: Any, _ subject: Any) {
        _upstream = upstream
        _subject = subject
    }
    func _attach(_ sink: _Sink) { _subject._attach(sink) }
    func connect() -> AnyCancellable {
        if let connection = _connection { return connection }
        let sink = _Sink({ _subject.send($0) }, { _subject.send(completion: $0) })
        _connection = AnyCancellable(sink)
        _upstream._attach(sink)
        return _connection!
    }
    func autoconnect() -> AnyPublisher {
        AnyPublisher { down in
            _users += 1
            down.onEnd {
                _users -= 1
                if _users > 0 { return }
                _connection?.cancel()
                _connection = nil
            }
            _subject._attach(down)
            if !down._done { connect() }
        }
    }
}

// The subscription of an `onReceive(_:perform:)`: the runtime takes the values and calls the
// action of the last build.
final class _Receiver {
    var _subscription: AnyCancellable?
    init(_ key: String, _ publisher: Any) {
        if publisher is Publisher { _subscription = publisher.sink { _received(key, $0) } }
    }
    func cancel() { _subscription?.cancel() }
}

// `Timer.publish`: one tick per interval of the virtual time.
func _timer(every interval: Double) -> _Multicast {
    AnyPublisher { down in
        let id = _startTicks(interval) { down.send(Date()) }
        down.onEnd { _stopTicks(id) }
    }.makeConnectable()
}
