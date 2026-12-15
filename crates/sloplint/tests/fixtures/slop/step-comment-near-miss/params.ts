export function total(
  // 1. the base amount
  base: number,
  // 2. the tax rate
  rate: number,
): number {
  return base * (1 + rate);
}
