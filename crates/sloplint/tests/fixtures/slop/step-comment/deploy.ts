export function deploy(config: string): void {
  // Step 1: Load the config
  const parsed = JSON.parse(config);

  // Step 2: Apply defaults
  // Retries stay low because the endpoint is not idempotent.
  const merged = { retries: 3, ...parsed };

  // Step 3: Send it
  console.log(merged);
}
