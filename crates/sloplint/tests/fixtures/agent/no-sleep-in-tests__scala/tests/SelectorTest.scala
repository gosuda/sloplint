import java.lang.Thread.{sleep}

class SelectorTest {
  def pause(sleepMs: Long): Unit = {
    val delay = sleepMs + 1
    sleep(delay)
  }
}
