class FakeClock { def sleep(ms: Long): Unit = () }

class ThreadBindingTest {
  def local(): Unit = {
    val Thread: FakeClock = new FakeClock
    Thread.sleep(10L)
    import Thread.sleep
    sleep(11L)
  }

  def mutable(): Unit = {
    var Thread = new FakeClock
    Thread.sleep(12L)
  }
}

trait ClockOwner {
  val other, Thread: FakeClock
  def pause(): Unit = Thread.sleep(13L)
}

class InjectedClock(Thread: FakeClock) {
  def pause(): Unit = Thread.sleep(14L)
}
