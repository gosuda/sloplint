import Foundation
import XCTest
@testable import ClockKit

final class ClockTests: XCTestCase {
    func testTicks() {
        let clock = WallClock()
        Thread.sleep(forTimeInterval: 0.25)
        XCTAssertEqual(clock.now, clock.now)
    }

    func testMicroPause() {
        WallClock().start()
        usleep(50_000)
        sleep(1)
    }

    func testComputedDelay() {
        WallClock().start()
        Thread.sleep(forTimeInterval: TimeInterval(0x10))
    }

    func testSignedDelays() {
        let pause: TimeInterval = -0.25
        Thread.sleep(forTimeInterval: -pause)
        Thread.sleep(forTimeInterval: -(-0.25))
        usleep(0xE)
        Thread.sleep(forTimeInterval: 0x0.Ep-2)
    }

    func testFoundationThreadDelays() {
        Foundation.Thread.sleep(forTimeInterval: 0.25)
        Foundation.Thread.sleep(forTimeInterval: 0)
    }
}
