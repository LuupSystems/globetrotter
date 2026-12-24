// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Example",
    dependencies: [
        .package(url: "https://github.com/hummingbird-project/swift-mustache", exact: "2.1.0")
    ],
    targets: [
        .executableTarget(
            name: "Example",
            dependencies: [.product(name: "Mustache", package: "swift-mustache")],
            resources: [.process("Resources")]
        ),
        .testTarget(name: "ExampleTests", dependencies: ["Example"]),
    ]
)
