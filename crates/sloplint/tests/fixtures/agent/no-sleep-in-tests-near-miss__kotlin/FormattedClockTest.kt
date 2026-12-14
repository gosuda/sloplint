class FormattedClockTest {
    fun advancesParameterClock(Thread: FakeClock) {
        Thread /* wait */ .sleep(10)
    }

    fun yields() {
        Thread /* wait */ .sleep(0)
        prefix.java.lang.Thread.sleep(10)
    }
}
