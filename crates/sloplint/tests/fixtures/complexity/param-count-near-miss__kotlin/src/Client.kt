fun connect(host: String, port: String, user: String, password, database: String, schema: String, timezone: String): String {
    return listOf(host, port, user, password, database, schema, timezone).joinToString(" ")
}
