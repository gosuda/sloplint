fun connect(host: String, port: String, user: String, password: String, database: String, schema: String, timezone: String): String {
    return listOf(host, port, user, password, database, schema, timezone).joinToString(" ")
}

data class Endpoint(val host: String, val port: String, val user: String, val password: String, val database: String, val schema: String, val timezone: String, val region: String)

class Remote : Connector {
    override fun connect(host: String, port: String, user: String, password: String, database: String, schema: String, timezone: String, region: String): String {
        return host
    }
}
