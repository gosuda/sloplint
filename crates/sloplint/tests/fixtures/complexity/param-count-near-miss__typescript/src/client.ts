export function connect(host: string, port: string, user: string, password: string, database: string, schema: string, timezone: string): string {
  return [host, port, user, password, database, schema, timezone].join(" ");
}

declare function run(callback: (...parts: string[]) => string): void;

run((host: string, port: string, user: string, password: string, database: string, schema: string, timezone: string, region: string) => host);
