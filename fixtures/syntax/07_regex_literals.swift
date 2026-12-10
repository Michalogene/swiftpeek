let r = /(\d+)-(\w+)/
let r2 = #/a/b/#
if let m = "12-ab".firstMatch(of: r) { print(m.1) }
