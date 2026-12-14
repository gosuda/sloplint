class FormattedClockSpec {
  def waits(): Unit = {
    Thread /* wait */ .sleep(10)
    java.lang.Thread
      .sleep(10)
    java./* wait */lang.Thread.sleep(0, 1)
    java.lang./* wait */Thread.sleep(0, 1)
    Thread . sleep(10)
    Thread
      .sleep(10)
  }
}
