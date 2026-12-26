export function connect(host: string, port: string, user: string, password: string, database: string, schema: string, timezone: string, region: string): string {
  return [host, port, user, password, database, schema, timezone, region].join(" ");
}
