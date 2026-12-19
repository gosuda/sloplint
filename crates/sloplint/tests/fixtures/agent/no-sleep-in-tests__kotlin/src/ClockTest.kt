import java.lang.Thread
import java.lang.Thread.sleep
import java.lang.Thread as JThread

class ClockTest {
    fun waits() {
        Thread.sleep(100)
        Thread.sleep(100, 500)
        java.lang.Thread.sleep(1)
        sleep(10)
        JThread.sleep(10)
    }
}
