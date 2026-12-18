package testutils

object Wait {
  def settle(): Unit = {
    Thread.sleep(25)
  }
}
