package sync

object Sync {
  def total(items: List[Int]): Int =
    try items.size
    catch {
      case e: RuntimeException =>
        e.printStackTrace()
        println(s"DEBUG: $items")
        0
    }
}
