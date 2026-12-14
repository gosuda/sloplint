class ClockSpec {
  def yields(clock: Clock): Unit = {
    Thread.sleep(0)
    clock.sleep(10)
  }
}
