import XCTest

final class UnimportedTests: XCTestCase {
    func testUnrelatedSleep() {
        let fake = FakeSleeper()
        fake.sleep(forTimeInterval: 1)
    }
}
