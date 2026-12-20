// Combine: the operators of `Publisher` (see combine.swift).

protocol Publisher {}
protocol ConnectablePublisher: Publisher {}

struct AnyPublisher<Output, Failure>: Publisher {
    var _start: (_Sink) -> Void
    init(_ source: Any) {
        if let source = source as? Publisher { _start = { source._attach($0) } } else { _start = source }
    }
    func _attach(_ sink: _Sink) { _start(sink) }
}

extension Publisher {
    func _attach(_ sink: _Sink) { receive(subscriber: sink) }
    func receive(subscriber: Any) { subscribe(subscriber) }

    // Values of `self` go to `next`, its end to `down` (or to `finish`).
    func _link(_ down: _Sink, _ next: @escaping (Any) -> Void, finish: ((Any) -> Void)? = nil) {
        let up = _Sink({ value in
            do { try next(value) } catch { down.fail(error) }
        }, finish ?? { down.end($0) })
        down.onEnd { up.cancel() }
        _attach(up)
    }

    // Ends.

    func sink(receiveCompletion: @escaping (Any) -> Void, receiveValue: @escaping (Any) -> Void) -> AnyCancellable {
        let sink = _Sink(receiveValue, receiveCompletion)
        _attach(sink)
        return AnyCancellable(sink)
    }
    func sink(receiveValue: @escaping (Any) -> Void) -> AnyCancellable {
        sink(receiveCompletion: { _ in }, receiveValue: receiveValue)
    }
    func assign(to keyPath: Any, on object: Any) -> AnyCancellable {
        sink { object[keyPath: keyPath] = $0 }
    }
    func assign(to published: Any) {
        let cancellable = sink { published._assign($0) }
    }
    func subscribe(_ other: Any) -> AnyCancellable {
        if let sink = other as? _Sink {
            _attach(sink)
            return AnyCancellable(sink)
        }
        if other is Subject { return sink(receiveCompletion: { other.send(completion: $0) }, receiveValue: { other.send($0) }) }
        let sink = _Sink({ value in _ = other.receive(value) }, { other.receive(completion: $0) })
        other.receive(subscription: sink)
        _attach(sink)
        return AnyCancellable(sink)
    }
    var values: [Any] {
        var all: [Any] = []
        sink { all.append($0) }.cancel()
        return all
    }

    // Each value.

    func eraseToAnyPublisher() -> AnyPublisher { AnyPublisher(self) }
    func setFailureType(to type: Any) -> AnyPublisher { AnyPublisher(self) }
    func assertNoFailure() -> AnyPublisher { AnyPublisher(self) }
    func subscribe(on scheduler: Any, options: Any? = nil) -> AnyPublisher { AnyPublisher(self) }
    func print(_ prefix: String = "", to stream: Any? = nil) -> AnyPublisher { AnyPublisher(self) }
    func map(_ transform: @escaping (Any) -> Any) -> AnyPublisher {
        AnyPublisher { down in _link(down) { down.send(transform($0)) } }
    }
    func tryMap(_ transform: @escaping (Any) throws -> Any) -> AnyPublisher {
        AnyPublisher { down in _link(down) { down.send(try transform($0)) } }
    }
    func compactMap(_ transform: @escaping (Any) -> Any?) -> AnyPublisher {
        AnyPublisher { down in _link(down) { if let value = transform($0) { down.send(value) } } }
    }
    func tryCompactMap(_ transform: @escaping (Any) throws -> Any?) -> AnyPublisher {
        AnyPublisher { down in _link(down) { if let value = try transform($0) { down.send(value) } } }
    }
    func filter(_ isIncluded: @escaping (Any) -> Bool) -> AnyPublisher {
        AnyPublisher { down in _link(down) { if isIncluded($0) { down.send($0) } } }
    }
    func tryFilter(_ isIncluded: @escaping (Any) throws -> Bool) -> AnyPublisher {
        AnyPublisher { down in _link(down) { if try isIncluded($0) { down.send($0) } } }
    }
    func replaceNil(with output: Any) -> AnyPublisher { map { $0 ?? output } }
    func decode(type: Any, decoder: Any) -> AnyPublisher { tryMap { try decoder.decode(type, from: $0) } }
    func encode(encoder: Any) -> AnyPublisher { tryMap { try encoder.encode($0) } }
    func ignoreOutput() -> AnyPublisher { filter { _ in false } }
    func removeDuplicates() -> AnyPublisher { removeDuplicates { $0 == $1 } }
    func removeDuplicates(by same: @escaping (Any, Any) -> Bool) -> AnyPublisher {
        AnyPublisher { down in
            var last: [Any] = []
            _link(down) { value in
                if let old = last.first, same(old, value) { return }
                last = [value]
                down.send(value)
            }
        }
    }
    func scan(_ initial: Any, _ next: @escaping (Any, Any) -> Any) -> AnyPublisher {
        AnyPublisher { down in
            var result = initial
            _link(down) {
                result = try next(result, $0)
                down.send(result)
            }
        }
    }
    func tryScan(_ initial: Any, _ next: @escaping (Any, Any) throws -> Any) -> AnyPublisher { scan(initial, next) }
    func handleEvents(receiveSubscription: ((Any) -> Void)? = nil, receiveOutput: ((Any) -> Void)? = nil, receiveCompletion: ((Any) -> Void)? = nil, receiveCancel: (() -> Void)? = nil, receiveRequest: ((Any) -> Void)? = nil) -> AnyPublisher {
        AnyPublisher { down in
            receiveSubscription?(down)
            var ended = false
            down.onEnd { if !ended { receiveCancel?() } }
            _link(down, { value in
                receiveOutput?(value)
                down.send(value)
            }, finish: { completion in
                ended = true
                receiveCompletion?(completion)
                down.end(completion)
            })
        }
    }

    // Which values.

    func dropFirst(_ count: Int = 1) -> AnyPublisher {
        AnyPublisher { down in
            var left = count
            _link(down) { if left > 0 { left -= 1 } else { down.send($0) } }
        }
    }
    func drop(while predicate: @escaping (Any) -> Bool) -> AnyPublisher {
        AnyPublisher { down in
            var dropping = true
            _link(down) { value in
                if dropping, predicate(value) { return }
                dropping = false
                down.send(value)
            }
        }
    }
    func drop(untilOutputFrom other: Any) -> AnyPublisher {
        AnyPublisher { down in
            var open = false
            other._link(down, { _ in open = true }, finish: { _ in })
            _link(down) { if open { down.send($0) } }
        }
    }
    func prefix(_ count: Int) -> AnyPublisher {
        AnyPublisher { down in
            var left = count
            if left <= 0 { return down.finish() }
            _link(down) {
                left -= 1
                down.send($0)
                if left == 0 { down.finish() }
            }
        }
    }
    func prefix(while predicate: @escaping (Any) -> Bool) -> AnyPublisher {
        AnyPublisher { down in _link(down) { if predicate($0) { down.send($0) } else { down.finish() } } }
    }
    func prefix(untilOutputFrom other: Any) -> AnyPublisher {
        AnyPublisher { down in
            other._link(down, { _ in down.finish() }, finish: { _ in })
            _link(down) { down.send($0) }
        }
    }
    func first() -> AnyPublisher { prefix(1) }
    func first(where predicate: @escaping (Any) -> Bool) -> AnyPublisher { filter(predicate).prefix(1) }
    func output(at index: Int) -> AnyPublisher { dropFirst(index).prefix(1) }

    // All the values, at the end.

    func _atEnd(_ result: @escaping ([Any]) -> [Any]) -> AnyPublisher {
        AnyPublisher { down in
            var all: [Any] = []
            _link(down, { all.append($0) }, finish: { completion in
                if case .finished = completion { for value in result(all) { down.send(value) } }
                down.end(completion)
            })
        }
    }
    func collect() -> AnyPublisher { _atEnd { [$0] } }
    func collect(_ count: Int) -> AnyPublisher {
        AnyPublisher { down in
            var part: [Any] = []
            _link(down, { value in
                part.append(value)
                if part.count < count { return }
                let full = part
                part = []
                down.send(full)
            }, finish: { completion in
                if !part.isEmpty { down.send(part) }
                down.end(completion)
            })
        }
    }
    func last() -> AnyPublisher { _atEnd { $0.suffix(1) } }
    func last(where predicate: @escaping (Any) -> Bool) -> AnyPublisher { filter(predicate).last() }
    func count() -> AnyPublisher { _atEnd { [$0.count] } }
    func min() -> AnyPublisher { _atEnd { $0.isEmpty ? [] : [$0.min()!] } }
    func max() -> AnyPublisher { _atEnd { $0.isEmpty ? [] : [$0.max()!] } }
    func reduce(_ initial: Any, _ next: @escaping (Any, Any) -> Any) -> AnyPublisher { _atEnd { [$0.reduce(initial, next)] } }
    func contains(_ output: Any) -> AnyPublisher { _atEnd { [$0.contains { $0 == output }] } }
    func contains(where predicate: @escaping (Any) -> Bool) -> AnyPublisher { _atEnd { [$0.contains(where: predicate)] } }
    func allSatisfy(_ predicate: @escaping (Any) -> Bool) -> AnyPublisher { _atEnd { [$0.allSatisfy(predicate)] } }
    func replaceEmpty(with output: Any) -> AnyPublisher {
        AnyPublisher { down in
            var empty = true
            _link(down, { value in
                empty = false
                down.send(value)
            }, finish: { completion in
                if empty { down.send(output) }
                down.end(completion)
            })
        }
    }

    // Failures.

    func mapError(_ transform: @escaping (Any) -> Any) -> AnyPublisher { `catch` { Fail(error: transform($0)) } }
    func replaceError(with output: Any) -> AnyPublisher { `catch` { _ in Just(output) } }
    func tryCatch(_ handler: @escaping (Any) throws -> Any) -> AnyPublisher { `catch`(handler) }
    func `catch`(_ handler: @escaping (Any) -> Any) -> AnyPublisher {
        AnyPublisher { down in
            _link(down, { down.send($0) }, finish: { completion in
                if case .failure(let error) = completion {
                    do { try handler(error)._link(down) { down.send($0) } } catch { down.fail(error) }
                } else {
                    down.finish()
                }
            })
        }
    }
    func retry(_ times: Int) -> AnyPublisher { times <= 0 ? AnyPublisher(self) : `catch` { _ in retry(times - 1) } }

    // Several publishers.

    func append(_ values: Any...) -> AnyPublisher { _Concat([self, _source(values)]) }
    func prepend(_ values: Any...) -> AnyPublisher { _Concat([_source(values), self]) }
    func merge(with others: Any...) -> AnyPublisher { Publishers.MergeMany([self] + others) }
    func combineLatest(_ others: Any..., transform: ((Any) -> Any)? = nil) -> AnyPublisher { _combined([self] + others, transform) }
    func zip(_ others: Any..., transform: ((Any) -> Any)? = nil) -> AnyPublisher { _zipped([self] + others, transform) }
    func flatMap(maxPublishers: Any? = nil, _ transform: @escaping (Any) -> Any) -> AnyPublisher { map(transform)._flat(latest: false) }
    func switchToLatest() -> AnyPublisher { _flat(latest: true) }
    func _flat(latest: Bool) -> AnyPublisher {
        AnyPublisher { down in
            var active = 1
            var current: _Sink?
            let ended = { (completion: Any) in
                active -= 1
                if case .failure = completion { down.end(completion) } else if active == 0 { down.finish() }
            }
            _link(down, { inner in
                if latest, let old = current, !old._done {
                    old.cancel()
                    active -= 1
                }
                active += 1
                let sink = _Sink({ down.send($0) }, ended)
                current = sink
                down.onEnd { sink.cancel() }
                inner._attach(sink)
            }, finish: ended)
        }
    }

    // Time.

    func receive(on scheduler: Any, options: Any? = nil) -> AnyPublisher { delay(for: 0, scheduler: scheduler) }
    func delay(for interval: DispatchTimeInterval, tolerance: Any? = nil, scheduler: Any, options: Any? = nil) -> AnyPublisher {
        let time = _seconds(interval)
        return AnyPublisher { down in
            _link(down, { value in _on(scheduler, after: time) { down.send(value) } },
                finish: { completion in _on(scheduler, after: time) { down.end(completion) } })
        }
    }
    func debounce(for interval: DispatchTimeInterval, scheduler: Any, options: Any? = nil) -> AnyPublisher {
        let time = _seconds(interval)
        return AnyPublisher { down in
            var turn = 0
            var waiting: [Any] = []
            _link(down, { value in
                turn += 1
                let mine = turn
                waiting = [value]
                _on(scheduler, after: time) {
                    if turn != mine { return }
                    waiting = []
                    down.send(value)
                }
            }, finish: { completion in
                for value in waiting { down.send(value) }
                down.end(completion)
            })
        }
    }
    func throttle(for interval: DispatchTimeInterval, scheduler: Any, latest: Bool) -> AnyPublisher {
        let time = _seconds(interval)
        return AnyPublisher { down in
            var closed = false
            var waiting: [Any] = []
            _link(down) { value in
                if closed {
                    if latest || waiting.isEmpty { waiting = [value] }
                    return
                }
                closed = true
                down.send(value)
                _on(scheduler, after: time) {
                    closed = false
                    let late = waiting
                    waiting = []
                    for value in late { down.send(value) }
                }
            }
        }
    }
    func timeout(_ interval: DispatchTimeInterval, scheduler: Any, options: Any? = nil, customError: (() -> Any)? = nil) -> AnyPublisher {
        let time = _seconds(interval)
        return AnyPublisher { down in
            var turn = 0
            let arm = {
                turn += 1
                let mine = turn
                _on(scheduler, after: time) {
                    if turn != mine { return }
                    if let customError { down.fail(customError()) } else { down.finish() }
                }
            }
            arm()
            _link(down) {
                arm()
                down.send($0)
            }
        }
    }

    // Sharing.

    func share() -> AnyPublisher { multicast(subject: PassthroughSubject()).autoconnect() }
    func multicast(subject: Any) -> _Multicast { _Multicast(self, subject) }
    func multicast(_ createSubject: () -> Any) -> _Multicast { _Multicast(self, createSubject()) }
    func makeConnectable() -> _Multicast { _Multicast(self, PassthroughSubject()) }
}

func _source(_ values: [Any]) -> Any {
    if values.count == 1, values[0] is Publisher { return values[0] }
    return _sequence(values)
}

func _sequence(_ values: Any) -> AnyPublisher {
    AnyPublisher { down in
        for value in values {
            if down._done { return }
            down.send(value)
        }
        down.finish()
    }
}

func _Concat(_ sources: [Any]) -> AnyPublisher {
    AnyPublisher { down in
        sources[0]._link(down, { down.send($0) }, finish: { completion in
            if case .failure = completion { down.end(completion) } else { sources[1]._link(down) { down.send($0) } }
        })
    }
}

func _combined(_ sources: [Any], _ transform: Any?) -> AnyPublisher {
    AnyPublisher { down in
        var last = sources.map { _ in [Any]() }
        var active = sources.count
        for (i, source) in sources.enumerated() {
            source._link(down, { value in
                last[i] = [value]
                if last.contains(where: { $0.isEmpty }) { return }
                let values = last.map { $0[0] }
                down.send(transform == nil ? _tuple(values) : _apply(transform!, values))
            }, finish: { completion in
                active -= 1
                if case .failure = completion { down.end(completion) } else if active == 0 { down.finish() }
            })
        }
    }
}

func _zipped(_ sources: [Any], _ transform: Any?) -> AnyPublisher {
    AnyPublisher { down in
        var queues = sources.map { _ in [Any]() }
        var ended = sources.map { _ in false }
        for (i, source) in sources.enumerated() {
            source._link(down, { value in
                queues[i].append(value)
                if queues.contains(where: { $0.isEmpty }) { return }
                let values = queues.map { $0[0] }
                queues = queues.map { Array($0.dropFirst()) }
                down.send(transform == nil ? _tuple(values) : _apply(transform!, values))
                if zip(queues, ended).contains(where: { $0.isEmpty && $1 }) { down.finish() }
            }, finish: { completion in
                ended[i] = true
                if case .failure = completion { down.end(completion) } else if queues[i].isEmpty { down.finish() }
            })
        }
    }
}
