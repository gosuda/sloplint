String connect(String host, String port, String user, String password, String database, String schema, String timezone) {
  return [host, port, user, password, database, schema, timezone].join(' ');
}

String openSession(String host, String port, {required String user, required String password, required String database, required String schema, required String timezone, required String region}) {
  return host;
}
