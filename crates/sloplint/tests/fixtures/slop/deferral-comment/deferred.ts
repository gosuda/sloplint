export function loadUser(id: string): { id: string; name: string } {
  // For now, return a hardcoded user.
  return { id, name: "Ada" };
}

export function verifyToken(token: string): boolean {
  // In a real implementation, this would check the signature.
  return token.length > 0;
}

/*
 * This is a simplified version of the rate limiter.
 * It keeps every counter in memory.
 */
export function allow(counts: Map<string, number>, key: string): boolean {
  const count = (counts.get(key) ?? 0) + 1;
  counts.set(key, count);
  return count <= 10;
}

export function price(amount: number): number {
  // TODO: replace this with the tax service
  return amount * 1.1;
}

export function round(amount: number): number {
  // Amounts are stored in cents.
  // For now, round half up.
  return Math.round(amount);
}

/*
 * Keep the existing format
 *
 * For now, return zero.
 */
export function fallback(): number {
  return 0;
}
