class ClockTest {
    fun waits(millis: Long) {
        Thread.sleep(millis)
        java.lang.Thread.sleep(1)
    }
}
