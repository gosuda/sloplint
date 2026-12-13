import java.lang.Thread.State

class ClockTest {
    fun waits(millis: Long) {
        Thread.sleep(millis)
        java.lang.Thread.sleep(1)
        Thread.sleep(0, 1)
    }
}
