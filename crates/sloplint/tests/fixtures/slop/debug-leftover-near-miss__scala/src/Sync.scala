package sync

import java.io.PrintWriter

object Sync {
  def total(items: List[Int], out: PrintWriter): Int =
    try items.size
    catch {
      case e: RuntimeException =>
        e.printStackTrace(out)
        println(s"total failed for $items")
        0
    }

  def debug(message: String): Unit =
    println(s"[DEBUG] $message")
}
