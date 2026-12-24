object Cache {
  def load(entries: Map[String, String], key: String): Option[String] = entries.get(key)

  def notImplemented(what: String): IllegalStateException =
    new IllegalStateException(s"$what is not implemented")

  def remove(key: String): Unit = {
    throw new UnsupportedOperationException()
  }
}
