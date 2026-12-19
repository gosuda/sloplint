class DelayTest {
  def pause(nanos: Int): Unit = {
    Thread.sleep(0, nanos)
    Thread.sleep(0L, math.abs(nanos))
    Thread.sleep(0, 1)
    Thread.sleep(0)
    Thread.sleep(0, 0)
    Thread.sleep(0, 1000000)
    Thread.sleep(-1, nanos)
  }
}
