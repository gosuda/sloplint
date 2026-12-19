import java.lang.Thread.sleep

class DirectShadowTest {
  def pause(): Unit = {
    var sleep: Long => Unit = _ => ()
    sleep(20L)
  }
}
