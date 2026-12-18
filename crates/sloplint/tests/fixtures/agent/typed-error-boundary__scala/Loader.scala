final case class Config(name: String)
object Loader { def load(path: String): Either[Throwable, Config] = Right(Config(path)) }
