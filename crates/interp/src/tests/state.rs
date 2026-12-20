//! Combine, the environment and SwiftData (ADR-0031), in script mode. `RunLoop.main.run(until:)`
//! lets the virtual time pass.

super::script_tests! {
    combine_subjects_and_operators: r#"
import Combine
let s = PassthroughSubject<Int, Never>()
var bag = Set<AnyCancellable>()
s.map { $0 * 2 }.filter { $0 > 2 }.sink { print("v", $0) }.store(in: &bag)
s.send(1); s.send(2); s.send(3)
let c = CurrentValueSubject<String, Never>("a")
let k = c.removeDuplicates().sink { print("c", $0) }
c.value = "b"; c.send("b"); c.send("c")
k.cancel(); c.send("z")
print(c.value, bag.count)
var list: [AnyCancellable] = []
Just(5).sink(receiveCompletion: { completion in
    switch completion { case .finished: print("done"); case .failure(let e): print(e) }
}, receiveValue: { print($0) }).store(in: &list)
print(list.count)
"# => "v 4\nv 6\nc a\nc b\nc c\nz 1\n5\ndone\n1";

    combine_published_is_a_publisher: r#"
import Combine
class Form: ObservableObject {
    @Published var name = ""
    @Published var valid = false
    private var cancellables = Set<AnyCancellable>()
    init() {
        $name.map { $0.count > 2 }.assign(to: &$valid)
        $name.dropFirst().sink { [weak self] new in print("old", self?.name ?? "?", "new", new) }
            .store(in: &cancellables)
        objectWillChange.sink { print("will change") }.store(in: &cancellables)
    }
}
let f = Form()
f.name = "ab"
print(f.valid)
f.name = "abc"
print(f.valid)
"# => "will change\nwill change\nold  new ab\nfalse\nwill change\nwill change\nold ab new abc\ntrue";

    combine_time_is_virtual: r#"
import Combine
class Search: ObservableObject {
    @Published var query = ""
    var bag = Set<AnyCancellable>()
    init() {
        $query.debounce(for: .milliseconds(300), scheduler: RunLoop.main).removeDuplicates()
            .sink { print("search", $0) }.store(in: &bag)
    }
}
let m = Search()
m.query = "a"; m.query = "ab"
print("typed")
RunLoop.main.run(until: Date() + 1)
let t = Timer.publish(every: 1, on: .main, in: .common).autoconnect().sink { _ in print("tick") }
RunLoop.main.run(until: Date() + 2.5)
t.cancel()
RunLoop.main.run(until: Date() + 2.5)
let timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { t in print("fire"); t.invalidate() }
RunLoop.main.run(until: Date() + 3)
print(timer.isValid)
"# => "typed\nsearch ab\ntick\ntick\nfire\nfalse";

    combine_several_publishers: r#"
import Combine
var bag = Set<AnyCancellable>()
let a = CurrentValueSubject<Int, Never>(1), b = PassthroughSubject<String, Never>()
Publishers.CombineLatest(a, b).map { n, s in "\(n)\(s)" }.sink { print($0) }.store(in: &bag)
a.combineLatest(b) { $0 + $1.count }.sink { print("sum", $0) }.store(in: &bag)
b.send("x"); a.send(2)
a.zip([7, 8].publisher).sink { x, y in print("zip", x, y) }.store(in: &bag)
[1, 2].publisher.flatMap { n in [n, n * 10].publisher }.collect().sink { print($0) }.store(in: &bag)
[1, 2, 3].publisher.merge(with: [4].publisher).prepend(0).append(9).collect().sink { print($0) }.store(in: &bag)
Publishers.MergeMany([Just(1), Just(2)]).collect().sink { print($0) }.store(in: &bag)
let inner = PassthroughSubject<AnyPublisher<Int, Never>, Never>()
inner.switchToLatest().sink { print("latest", $0) }.store(in: &bag)
let old = PassthroughSubject<Int, Never>()
inner.send(old.eraseToAnyPublisher()); old.send(1)
inner.send(Just(2).eraseToAnyPublisher()); old.send(3)
"# => "1x\nsum 2\n2x\nsum 3\nzip 2 7\n[1, 10, 2, 20]\n[0, 1, 2, 3, 4, 9]\n[1, 2]\nlatest 1\nlatest 2";

    combine_failures: r#"
import Combine
struct Bad: Error {}
var bag = Set<AnyCancellable>()
Fail<Int, Bad>(error: Bad()).replaceError(with: 7).sink { print($0) }.store(in: &bag)
["1", "x"].publisher.tryMap { s -> Int in guard let n = Int(s) else { throw Bad() }; return n }
    .sink(receiveCompletion: { if case .failure(let e) = $0 { print("failed", e is Bad) } }, receiveValue: { print($0) })
    .store(in: &bag)
Just("[1,2]").map { Data($0.utf8) }.decode(type: [Int].self, decoder: JSONDecoder())
    .catch { _ in Just([]) }.sink { print($0) }.store(in: &bag)
Future<Int, Never> { done in DispatchQueue.main.asyncAfter(deadline: .now() + 1) { done(.success(42)) } }
    .sink { print("future", $0) }.store(in: &bag)
URLSession.shared.dataTaskPublisher(for: URL(string: "https://a.b")!).map(\.data)
    .receive(on: DispatchQueue.main)
    .sink(receiveCompletion: { if case .failure(let e) = $0 { print(e.localizedDescription) } }, receiveValue: { _ in })
    .store(in: &bag)
RunLoop.main.run(until: Date() + 2)
"# => "7\n1\nfailed true\n[1, 2]\nThe Internet connection appears to be offline.\nfuture 42";

    combine_custom_publisher_and_subscriber: r#"
import Combine
struct Countdown: Publisher {
    typealias Output = Int
    typealias Failure = Never
    let from: Int
    func receive<S: Subscriber>(subscriber: S) where S.Input == Int, S.Failure == Never {
        subscriber.receive(subscription: Steps(subscriber, from))
    }
    final class Steps<S: Subscriber>: Subscription {
        let target: S
        var n: Int
        init(_ target: S, _ n: Int) { self.target = target; self.n = n }
        func request(_ demand: Subscribers.Demand) {
            while n > 0 { _ = target.receive(n); n -= 1 }
            target.receive(completion: .finished)
        }
        func cancel() {}
    }
}
final class Printer: Subscriber {
    func receive(subscription: Subscription) { subscription.request(.unlimited) }
    func receive(_ input: Int) -> Subscribers.Demand { print("got", input); return .none }
    func receive(completion: Subscribers.Completion<Never>) { print("end") }
}
let k = Countdown(from: 2).map { $0 * 10 }.sink { print($0) }
Countdown(from: 2).subscribe(Printer())
let center = NotificationCenter.default.publisher(for: Notification.Name("saved")).sink { print($0.name.rawValue) }
NotificationCenter.default.post(name: Notification.Name("saved"), object: nil)
"# => "20\n10\ngot 2\ngot 1\nend\nsaved";

    models_are_stored_and_fetched: r#"
import SwiftData
@Model final class Trip {
    var name: String
    var day: Int?
    init(name: String, day: Int? = nil) { self.name = name; self.day = day }
}
let container = try ModelContainer(for: Trip.self, configurations: ModelConfiguration(isStoredInMemoryOnly: true))
let context = container.mainContext
let paris = Trip(name: "paris 10", day: 3), rome = Trip(name: "Rome", day: 1), small = Trip(name: "Paris 9")
for t in [paris, rome, small] { context.insert(t) }
func names(_ d: FetchDescriptor<Trip>) throws -> [String] { try context.fetch(d).map { $0.name } }
print(try names(FetchDescriptor<Trip>(sortBy: [SortDescriptor(\.name)])))
print(try names(FetchDescriptor<Trip>(sortBy: [SortDescriptor(\Trip.day, order: .reverse)])))
let wanted = "Rome"
print(try names(FetchDescriptor<Trip>(predicate: #Predicate { $0.name == wanted })))
var first = FetchDescriptor(predicate: #Predicate<Trip> { trip in trip.name.localizedStandardContains("PAR") }, sortBy: [.init(\.name)])
first.fetchLimit = 1
print(try names(first))
print(paris.modelContext != nil, Trip(name: "x").modelContext == nil, paris.id == paris.persistentModelID, paris.id == rome.id)
try context.save()
context.delete(rome)
print(try context.fetchCount(FetchDescriptor<Trip>()), rome.modelContext == nil)
context.rollback()
print(try context.fetchCount(FetchDescriptor<Trip>()))
try context.delete(model: Trip.self, where: #Predicate { $0.day == nil })
print(try names(FetchDescriptor<Trip>()))
"# => "[\"Paris 9\", \"paris 10\", \"Rome\"]\n[\"paris 10\", \"Rome\", \"Paris 9\"]\n[\"Rome\"]\n[\"Paris 9\"]\ntrue true true false\n2 true\n3\n[\"paris 10\", \"Rome\"]";

    relationships_keep_both_sides: r#"
import SwiftData
@Model final class Trip {
    var name: String
    @Relationship(deleteRule: .cascade, inverse: \Item.trip) var items: [Item] = []
    init(name: String) { self.name = name }
}
@Model final class Item {
    var title: String
    var trip: Trip?
    var tags: [Tag] = []
    init(title: String, trip: Trip? = nil) { self.title = title; self.trip = trip }
}
@Model final class Tag {
    @Attribute(.unique) var text: String
    var items: [Item] = []
    init(_ t: String) { text = t }
}
let context = ModelContext(try ModelContainer(for: Trip.self, Item.self, Tag.self))
let paris = Trip(name: "Paris"), rome = Trip(name: "Rome")
context.insert(paris); context.insert(rome)
let hat = Item(title: "hat", trip: paris)
paris.items.append(Item(title: "coat"))
print(paris.items.map(\.title), paris.items[1].trip?.name ?? "-")
print(try context.fetchCount(FetchDescriptor<Item>()))
hat.trip = rome
print(paris.items.count, rome.items.count)
let red = Tag("red")
hat.tags.append(red)
print(red.items.map(\.title))
context.delete(paris)
print(try context.fetch(FetchDescriptor<Item>()).map(\.title))
context.delete(hat)
print(rome.items.count, red.items.count, try context.fetch(FetchDescriptor<Tag>()).count)
"# => "[\"hat\", \"coat\"] Paris\n2\n1 1\n[\"hat\"]\n[\"hat\"]\n0 0 1";

    sorted_using_comparators: r#"
struct P { var name: String; var age: Int }
let people = [P(name: "b", age: 2), P(name: "a", age: 2), P(name: "c", age: 1)]
print(people.sorted(using: KeyPathComparator(\.age)).map(\.name))
print(people.sorted(using: [KeyPathComparator(\P.age, order: .reverse), KeyPathComparator(\P.name)]).map(\.name))
print([3, 1, 2].sorted(using: SortDescriptor(\.self, order: .reverse)))
"# => "[\"c\", \"b\", \"a\"]\n[\"a\", \"b\", \"c\"]\n[3, 2, 1]";

    environment_values_of_the_project: r#"
import SwiftUI
struct Key: EnvironmentKey { static let defaultValue = 3 }
enum Other { struct Key: EnvironmentKey { static let defaultValue: String? = nil } }
extension EnvironmentValues {
    var size: Int { get { self[Key.self] } set { self[Key.self] = newValue } }
    var title: String? { get { self[Other.Key.self] } set { self[Other.Key.self] = newValue } }
    @Entry var gap = 12
    var isWide: Bool { horizontalSizeClass == .regular }
}
var values = EnvironmentValues()
print(values.size, values.title ?? "none", values.gap, values.isWide)
values.size = 4
values.title = "t"
values.gap += 1
print(values.size, values.title ?? "none", values.gap)
"# => "3 none 12 false\n4 t 13";
}
