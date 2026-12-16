import Foundation
import XCTest

private extension Thread {
    static func poll(forTimeInterval delay: TimeInterval) {}
}

final class IntervalTests: XCTestCase {
    func testNonblockingIntervals() {
        Thread.sleep(forTimeInterval: 0.0)
        Thread.sleep(forTimeInterval: 0.0e+8)
        Thread.sleep(forTimeInterval: 0x0.0p-2)
        Thread.sleep(forTimeInterval: -0.25)
        Thread.sleep(forTimeInterval: (+0.0))
        usleep(0b0_0)
        sleep(0o0)
        usleep(0x00)
        Thread.poll(forTimeInterval: 1)
    }
}
