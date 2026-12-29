// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "Evenfall",
    platforms: [.iOS(.v17)],
    products: [.library(name: "Evenfall", targets: ["Evenfall"])],
    targets: [
        .target(name: "Evenfall", resources: [.process("Resources")])
    ]
)
