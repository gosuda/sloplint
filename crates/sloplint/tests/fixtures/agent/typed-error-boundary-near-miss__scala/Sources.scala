object Custom { class Either[L, R] }
import Custom.{Either}
import scala.{Either as StandardEither}
object Sources {
  def load(): Either[Throwable, Int] = new Either[Throwable, Int]
}
