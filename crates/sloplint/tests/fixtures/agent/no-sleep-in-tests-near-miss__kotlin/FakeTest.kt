object Thread {
    fun sleep(millis: Long) {}
}

class FakeTest {
    fun advancesClock() {
        Thread.sleep(10)
    }
}
