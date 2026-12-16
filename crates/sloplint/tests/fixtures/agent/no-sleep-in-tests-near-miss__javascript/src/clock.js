export function measureQuantum() {
  const start = performance.now();
  Bun.sleepSync(1);
  return performance.now() - start;
}
