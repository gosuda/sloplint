class ClockTest {
    fun yields(clock: Clock) {
        Thread.sleep(0)
        clock.sleep(10)
    }
}
