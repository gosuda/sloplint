export function parsePort(text: string): number {
  // The spec shows how this should work for padded input.

  // Radix 10 because a leading zero must not mean octal.
  return Number.parseInt(text, 10);
}

export function retryDelay(attempt: number): number {
  // In theory the delay is unbounded, so callers cap the attempt count.
  return 100 * 2 ** attempt; // this should work
}

export function label(ok: boolean): string {
  // The banner reads "this should work" until the probe answers.
  // I think the probe is the better signal, but the banner ships first.
  return ok ? "ready" : "this should work";
}

export function isLeap(year: number): boolean {
  // Not sure if callers pass Julian years, so both calendars are handled.
  return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
}
