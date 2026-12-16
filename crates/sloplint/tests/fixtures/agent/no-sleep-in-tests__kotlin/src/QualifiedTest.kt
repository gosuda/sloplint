package shadowed

class Thread {
    companion object {
        fun sleep(millis: Long) = Unit
    }
}

class QualifiedTest {
    fun waits() {
        Thread.sleep(10)
        java.lang.Thread.sleep(10)
    }
}
