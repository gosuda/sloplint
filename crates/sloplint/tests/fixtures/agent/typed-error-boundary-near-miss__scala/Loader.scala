sealed trait LoadError
final case class Config(name: String)
object Loader { def load(path: String): Either[LoadError, Config] = Right(Config(path)) }
