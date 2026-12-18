// swift-tools-version: 5.9
import PackageDescription
let package = Package(name: "MJHub", platforms: [.macOS(.v12), .iOS(.v15)],
    products: [.library(name: "MJHub", targets: ["MJHub"])],
    targets: [.target(name: "MJHub")])
