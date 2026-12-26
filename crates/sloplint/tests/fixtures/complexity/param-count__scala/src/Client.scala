object Client {
  def connect(host: String, port: String, user: String, password: String, database: String, schema: String, timezone: String, region: String): String = {
    Seq(host, port, user, password, database, schema, timezone, region).mkString(" ")
  }
}
