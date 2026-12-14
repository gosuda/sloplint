package virtual {
  import application.Thread

  class VirtualSpec {
    def advancesClock(): Unit = Thread.sleep(10)
  }
}

package realtime {
  class RealtimeSpec {
    def waits(): Unit = Thread.sleep(10)
  }
}
