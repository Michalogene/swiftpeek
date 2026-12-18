// swift-tools-version:5.9
// A multi-target app package used by SwiftPeek's tests (Stage 14b): target discovery, a local
// package product, loose PNG / JPEG images, a target catalog and `Bundle.module` resources.
import PackageDescription

let package = Package(
    name: "Shop",
    platforms: [.iOS(.v17)],
    products: [
        .library(name: "ShopUI", targets: ["ShopUI"]),
    ],
    dependencies: [
        .package(path: "../DesignKit"),
    ],
    targets: [
        .executableTarget(name: "ShopApp", dependencies: ["ShopUI"]),
        .target(
            name: "ShopUI",
            dependencies: ["ShopCore", .product(name: "DesignKit", package: "DesignKit")],
            exclude: ["Notes.md"],
            resources: [.process("Resources")]
        ),
        .target(name: "ShopCore"),
        // Not a dependency of ShopUI: its `ProductCard` and its `accent` color must not be
        // seen by ShopUI's previews.
        .target(name: "Legacy", resources: [.process("Resources")]),
        .testTarget(name: "ShopUITests", dependencies: ["ShopUI"]),
    ]
)
