// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Bolo",
    platforms: [.macOS(.v13)],
    products: [.executable(name: "Bolo", targets: ["Bolo"])],
    targets: [
        .target(name: "DictationCore"),
        .executableTarget(name: "Bolo", dependencies: ["DictationCore"],
                          resources: [.copy("Resources/Fonts")]),
        .testTarget(name: "DictationCoreTests", dependencies: ["DictationCore"]),
        .testTarget(name: "DictationAppTests", dependencies: ["Bolo"])
    ]
)
