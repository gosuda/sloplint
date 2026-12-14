object Thread {
  def sleep(millis: Long): Unit = ()
}

class FakeSpec {
  def advancesClock(): Unit = {
    Thread.sleep(10)
  }
}
