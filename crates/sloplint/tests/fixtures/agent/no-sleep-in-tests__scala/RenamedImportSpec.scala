import application.{Thread => TestClock, Ticker}

class RenamedImportSpec {
  def waits(): Unit = Thread.sleep(10)
}
