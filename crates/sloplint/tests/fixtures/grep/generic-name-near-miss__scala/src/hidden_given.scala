trait Codec:
  def process(raw: String): Int

object Instances:
  private given Codec with
    def process(raw: String): Int = raw.length
