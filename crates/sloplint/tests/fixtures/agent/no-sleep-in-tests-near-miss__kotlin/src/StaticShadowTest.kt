import java.lang.Thread.sleep

class StaticShadowTest {
    fun sleep(millis: Int) {}
    fun advancesClock() {
        sleep(10)
    }
}
