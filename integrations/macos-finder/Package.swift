// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "TicketryFinderShared",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .library(name: "TicketryFinderShared", targets: ["TicketryFinderShared"]),
    ],
    targets: [
        .target(
            name: "TicketryFinderShared",
            path: "Sources/TicketryFinderShared"
        ),
        .testTarget(
            name: "TicketryFinderSharedTests",
            dependencies: ["TicketryFinderShared"],
            path: "Tests/TicketryFinderSharedTests"
        ),
    ]
)