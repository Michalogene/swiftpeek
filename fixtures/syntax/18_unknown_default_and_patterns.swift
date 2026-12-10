switch scheme {
case .light: break
case .dark: break
@unknown default: break
}
if case let .some(x) = optional, x > 0 {}
for case let x? in [1, nil, 3] { print(x) }
