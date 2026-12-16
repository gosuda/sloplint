export function deploy(config: string): void {
  // Step 1: Load the config
  const parsed = JSON.parse(config);

  // Step 2: Apply defaults
  // Retries stay low because the endpoint is not idempotent.
  const merged = { retries: 3, ...parsed };

  // Step 3: Send it
  console.log(merged);
}

export function report(result: string) {
  type Callback = (
    // 1. response code
    code: number,
    // 2. response text
    text: string,
  ) => void;
  // 1. Create the handler
  const handler: Callback = (code, text) => console.log(code, text);
  // 2. Deliver the result
  handler(200, result);
}
