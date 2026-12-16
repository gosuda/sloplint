import Thread.{sleep}

class ParamTest {
  def pause(sleep: Long => Unit): Unit = sleep(20L)
}
