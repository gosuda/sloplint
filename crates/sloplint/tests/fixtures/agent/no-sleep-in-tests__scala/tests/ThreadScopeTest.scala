class FakeClock { def sleep(ms: Long): Unit = () }

class ThreadScopeTest {
  def local(): Unit = {
    val `Thread` = new FakeClock
    Thread.sleep(10L)
    java.lang.Thread.sleep(11L)
  }

  def sibling(): Unit = Thread.sleep(12L)

  def typeOnly(): Unit = {
    type Thread = FakeClock
    Thread.sleep(13L)
  }

  def imported(): Unit = {
    import Thread.sleep
    sleep(14L)
  }

  def localImport(): Unit = {
    val Thread = new FakeClock
    import Thread.sleep
    sleep(15L)
  }
}
