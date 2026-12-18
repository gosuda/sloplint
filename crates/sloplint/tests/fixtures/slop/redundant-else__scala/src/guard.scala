object Guard {
  def check(stop: Boolean): Unit = {
    if (stop) {
      return
    } else {
      proceed()
    }
    finish()
  }

  def fail(code: Int): Unit = {
    if (code < 0) {
      throw new IllegalArgumentException("negative")
    } else {
      consume(code)
    }
    finish()
  }

  def direct(stop: Boolean): Unit = {
    if (stop) return else proceed()
    finish()
  }

  def nested(stop: Boolean): Unit = {
    if (stop) return else { List(1).foreach { n => val x = n + 1; consume(x) } }
    finish()
  }

  def proceed(): Unit = ()
  def finish(): Unit = ()
  def consume(code: Int): Unit = ()
}
