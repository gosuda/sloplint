private val Thread = FakeClock()

class TopLevelClockTest {
    fun advancesClock() {
        Thread.sleep(10)
    }
}
