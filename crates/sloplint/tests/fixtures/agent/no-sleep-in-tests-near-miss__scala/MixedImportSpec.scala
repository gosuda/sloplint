import java.lang.{Runnable}, application.Thread

class MixedImportSpec {
  def advancesClock(): Unit = Thread.sleep(10)
}
