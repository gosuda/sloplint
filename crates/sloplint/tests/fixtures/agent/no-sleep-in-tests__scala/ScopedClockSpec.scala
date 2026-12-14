class MemberSpec(clock: Clock) {
  def advancesClock(): Unit = Thread.sleep(10)

  private val Thread = clock
}

class LocalSpec {
  def advancesClock(clock: Clock): Unit = {
    val Thread = clock
    Thread.sleep(10)
  }

  def waits(): Unit = Thread.sleep(10)
}
