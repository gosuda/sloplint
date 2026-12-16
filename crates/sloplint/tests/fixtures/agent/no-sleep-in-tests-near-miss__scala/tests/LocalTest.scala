import java.lang.Thread.*

class LocalTest {
  def pause(): Unit = {
    val sleep: Long => Unit = _ => ()
    sleep(20L)
  }
}
