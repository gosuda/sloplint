String connect(String host, String port, String user, String password, String database, String schema, String timezone, String region) {
  return [host, port, user, password, database, schema, timezone, region].join(' ');
}
