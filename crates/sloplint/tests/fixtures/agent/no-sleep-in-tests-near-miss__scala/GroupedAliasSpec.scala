import application.{Clock => Thread, Ticker}

class GroupedAliasSpec {
  def advancesClock(): Unit = Thread.sleep(10)
}
