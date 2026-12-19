class ComputedTest {
    fun waits(base: Long, nanos: Int) {
        Thread.sleep(base + 0)
        Thread.sleep(maxOf(base, 0L))
        Thread.sleep(0, (nanos + 0))
        Thread.sleep((+0L), 0)
        Thread.sleep(1)
    }
}
