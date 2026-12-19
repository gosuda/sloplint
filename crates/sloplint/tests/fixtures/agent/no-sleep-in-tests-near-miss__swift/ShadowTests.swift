import Foundation
import XCTest

private func usleep(_ micros: UInt32) {}

private final class Thread {
    static func sleep(forTimeInterval: TimeInterval) {}
}

final class ShadowTests: XCTestCase {
    func testFakeClock() {
        usleep(500)
        Thread.sleep(forTimeInterval: 1)
    }

    func testZeroDelays() {
        Foundation.Thread.sleep(forTimeInterval: 0)
        Thread.sleep(forTimeInterval: 0.0)
    }

    func testProductionPath() async {
        try await Task.sleep(for: .seconds(2))
    }
}
