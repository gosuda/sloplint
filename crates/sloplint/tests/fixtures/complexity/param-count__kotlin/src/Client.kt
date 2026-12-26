fun connect(host: String, port: String, user: String, password: String, database: String, schema: String, timezone: String, region: String): String {
    return listOf(host, port, user, password, database, schema, timezone, region).joinToString(" ")
}

interface Connector {
    fun connect(host: String, port: String, user: String, password: String, database: String, schema: String, timezone: String, region: String): String
}
