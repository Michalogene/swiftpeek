// swift-tools-version:5.9
// A small app package used by SwiftPeek's tests (Stage 14a): asset catalogs with color sets,
// SVG / PDF / PNG image sets and custom fonts.
import PackageDescription

let package = Package(
    name: "BrandApp",
    platforms: [.iOS(.v17)],
    products: [.library(name: "BrandApp", targets: ["BrandApp"])],
    targets: [
        .target(
            name: "BrandApp",
            resources: [.process("Resources")]
        )
    ]
)
