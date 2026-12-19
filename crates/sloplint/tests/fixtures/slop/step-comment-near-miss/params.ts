export function total(
  // 1. the base amount
  base: number,
  // 2. the tax rate
  rate: number,
): number {
  return base * (1 + rate);
}

export function makeHandler() {
  type Callback = (
    // 1. status code
    status: number,
    // 2. response body
    body: string,
  ) => void;
  const handler: Callback = (code, text) => console.log(code, text);
  return handler;
}

export function buildClient() {
  interface Client {
    request(
      // 1. server name
      host: string,
      // 2. request timeout
      timeout: number,
    ): void;
  }
  return (client: Client) => client.request("example.org", 50);
}
