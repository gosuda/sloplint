// swift-tools-version: 6.0
import PackageDescription
let package = Package(name: "Proof", targets: [
    .target(name: "Leaf", path: "Sources/Leaf", sources: ["Payload.swift"]),
    .target(name: "Bridge", dependencies: [.target(name: "Leaf")], path: "Sources/Bridge", sources: ["Pass.swift"]),
    .target(name: "Front", dependencies: [.target(name: "Bridge")], path: "Sources/Front", sources: ["API.swift"])
])
