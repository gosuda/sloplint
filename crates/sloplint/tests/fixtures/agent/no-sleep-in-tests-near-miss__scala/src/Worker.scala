object Worker {
  def poll(): Unit = {
    Thread.sleep(20)
  }
}
