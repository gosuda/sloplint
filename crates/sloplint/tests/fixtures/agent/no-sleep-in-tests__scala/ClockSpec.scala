class ClockSpec {
  def waits(millis: Long): Unit = {
    Thread.sleep(millis)
    java.lang.Thread.sleep(1)
  }
}
