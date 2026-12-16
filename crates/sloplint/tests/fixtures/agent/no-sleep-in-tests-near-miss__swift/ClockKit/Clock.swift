import Foundation

final class WallClock {
    var now: Date { Date() }

    func start() {
        Thread.sleep(forTimeInterval: 0.5)
    }
}
