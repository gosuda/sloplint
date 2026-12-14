import application.{Clock => Thread}

class LookalikeSpec {
  def advancesClock(): Unit = {
    Thread.sleep(10)
  }
}
