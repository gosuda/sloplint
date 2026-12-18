object Custom { class Either[L, R] }
import Custom.*
import scala.{Either}
import java.lang.{Throwable}
object Sources {
  def load(): Either[Throwable, Int] = Right(1)
}
