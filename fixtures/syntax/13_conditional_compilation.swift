#if DEBUG
let env = "debug"
#elseif canImport(UIKit)
let env = "uikit"
#else
let env = "release"
#endif
