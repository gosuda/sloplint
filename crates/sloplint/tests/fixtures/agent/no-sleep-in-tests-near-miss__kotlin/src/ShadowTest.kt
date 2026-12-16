class ShadowTest {
    fun usesFake(Thread: Sleeper) {
        Thread.sleep(10)
    }
}

class Sleeper {
    fun sleep(millis: Int) {}
}
