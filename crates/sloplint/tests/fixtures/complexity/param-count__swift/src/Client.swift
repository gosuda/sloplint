func connect(host: String, port: String, user: String, password: String, database: String, schema: String, timezone: String, region: String) -> String {
    return [host, port, user, password, database, schema, timezone, region].joined(separator: " ")
}
