import java.lang.{ Runnable, Thread }
import java.lang.Thread.State

class ClockSpec {
  def waits(millis: Long): Unit = {
    Thread.sleep(millis)
    java.lang.Thread.sleep(1)
    Thread.sleep(0, 1)
  }
}
