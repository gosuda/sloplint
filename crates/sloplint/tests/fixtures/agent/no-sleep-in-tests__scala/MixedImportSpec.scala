import application.{Clock}, java.lang.Thread

class MixedImportSpec {
  def waits(): Unit = Thread.sleep(10)
}
