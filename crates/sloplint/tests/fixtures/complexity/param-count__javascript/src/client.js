export function connect(host, port, user, password, database, schema, timezone, region) {
  return [host, port, user, password, database, schema, timezone, region].join(" ");
}
