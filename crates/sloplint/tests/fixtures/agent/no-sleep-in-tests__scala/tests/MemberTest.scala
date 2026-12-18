import java.lang.Thread.{sleep}

class MemberTest {
  def sleep(ms: Long): Unit = ()
  def pause(): Unit = {
    sleep(20L)
    java.lang.Thread.sleep(30L)
  }
}
