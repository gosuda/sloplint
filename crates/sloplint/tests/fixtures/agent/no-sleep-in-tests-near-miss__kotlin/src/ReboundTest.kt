package rebound

object java {
    object lang {
        object Thread {
            fun sleep(millis: Long) = Unit
        }
    }
}

class ReboundTest {
    fun usesFake() {
        java.lang.Thread.sleep(10)
    }
}
