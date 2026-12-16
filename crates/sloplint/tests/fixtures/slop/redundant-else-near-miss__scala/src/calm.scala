object Calm {
  def tail(stop: Boolean): Unit = {
    if (stop) {
      return
    } else {
      proceed()
    }
  }

  def chained(code: Int): Unit = {
    if (code < 0) {
      return
    } else if (code == 0) {
      reset()
    } else {
      consume(code)
    }
    finish()
  }

  def unproven(stop: Boolean): Unit = {
    if (stop) {
      sys.error("boom")
    } else {
      proceed()
    }
    finish()
  }

  def valued(stop: Boolean): Int = {
    val result = if (stop) {
      return 0
    } else {
      1
    }
    result
  }

  def empty(stop: Boolean): Unit = {
    if (stop) {
      return
    } else {
    }
    finish()
  }

  def scoped(stop: Boolean): Unit = {
    val x = 1
    if (stop) return else { val x = 2; consume(x) }
    consume(x)
  }

  def indented(stop: Boolean): Unit =
    if stop then return
    else
      def step(): Unit = ()
      step()
    proceed()

  def proceed(): Unit = ()
  def reset(): Unit = ()
  def consume(code: Int): Unit = ()
}
