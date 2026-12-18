// swift-tools-version:5.9
// A local design-system package used by SwiftPeek's tests (Stage 14b), depended on by the Shop
// package (`.package(path:)`) and the XcodeShop project (a local package reference).
import PackageDescription

let package = Package(
    name: "DesignKit",
    platforms: [.iOS(.v17)],
    products: [
        .library(name: "DesignKit", targets: ["DesignKit"]),
    ],
    targets: [
        .target(name: "DesignKit", resources: [.process("Resources")]),
    ]
)
