class FormattedClockSpec {
  def waits(clock: Clock): Unit = {
    val Thread = clock
    Thread /* wait */ .sleep(10)
    java.lang.Thread
      .sleep(0)
    worker.java.lang.Thread
      .sleep(10)
  }
}
