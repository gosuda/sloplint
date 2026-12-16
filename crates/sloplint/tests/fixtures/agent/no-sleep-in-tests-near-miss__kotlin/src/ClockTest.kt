class ClockTest {
    fun yields() {
        Thread.sleep(0)
        Thread.sleep(0L)
        Thread.sleep(0, 0)
        Thread.sleep((0))
        Thread.sleep(+0)
        Thread.sleep(0x0)
        Thread.sleep(0b0)
        Thread.sleep(-1)
        Thread.sleep(0, -1)
        Thread.sleep(0, 1_000_000)
        kotlinx.coroutines.delay(10)
    }
}
