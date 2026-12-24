export function parsePort(text: string): number {
  // This should work for most inputs.
  return Number.parseInt(text, 10);
}

export function retryDelay(attempt: number): number {
  // Backoff in milliseconds. Adjust as needed.
  return 100 * 2 ** attempt;
}

/*
 * Hopefully this handles the trailing slash.
 */
export function join(base: string, path: string): string {
  return base.replace(/\/$/, "") + "/" + path;
}

export function isLeap(year: number): boolean {
  // Not sure if this is correct for years before 1582.
  return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
}
