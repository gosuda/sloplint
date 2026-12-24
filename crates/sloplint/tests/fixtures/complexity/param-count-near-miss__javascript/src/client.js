export function connect(host, port, user, password, database, schema, timezone) {
  return [host, port, user, password, database, schema, timezone].join(" ");
}
