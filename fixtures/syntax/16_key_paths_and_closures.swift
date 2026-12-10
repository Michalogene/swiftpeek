let names = people.map(\.name)
let sorted = people.sorted { $0.age < $1.age }
let adult = people.filter { p in p.age >= 18 }
let b = people.contains(where: \.isAdmin)
