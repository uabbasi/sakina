// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Sakina",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "SakinaCore", targets: ["SakinaCore"])],
    targets: [
        .target(name: "SakinaCore", resources: [.copy("Phone.html"), .copy("PhoneConnection.sh"),
                                              .copy("Resources/Readings"), .copy("Resources/HermesConnector"), .copy("Resources/HermesRuntime")]),
        .testTarget(name: "SakinaCoreTests", dependencies: ["SakinaCore"])
    ]
)
