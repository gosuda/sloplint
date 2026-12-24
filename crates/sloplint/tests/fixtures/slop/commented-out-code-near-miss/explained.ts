/** total(prices) */
export function total(prices: number[]): number {
  // Example:
  // total([1, 2]);
  let sum = 0;
  for (const price of prices) {
    // Negative prices are refunds, so they stay in the sum.
    sum += price;
  }
  // Same as prices.reduce(add, 0) but without the callback.
  // total(...)
  return sum; // log(sum);
}

// See https://example.com/pricing?mode=sum;
export const version = 2;

export function merge(defaults: object, extra: object): object {
  // Equivalent to assign(defaults, extra);

  // const options = {
  //   ...defaults,
  // };
  return { ...defaults, ...extra };
}
