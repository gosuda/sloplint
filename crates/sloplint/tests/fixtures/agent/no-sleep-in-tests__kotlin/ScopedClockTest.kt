class MemberClockTest {
    private val Thread = FakeClock()

    fun advancesClock() {
        Thread.sleep(10)
    }
}

class ScopedClockTest {
    fun advancesParameterClock(Thread: FakeClock) {
        Thread.sleep(10)
    }

    fun advancesLocalClock() {
        val Thread = FakeClock()
        Thread.sleep(10)
    }

    fun advancesQualifiedClock(java: FakeJava) {
        java.lang.Thread.sleep(10)
    }

    fun waits() {
        Thread.sleep(10)
        java.lang.Thread.sleep(10)
    }
}
