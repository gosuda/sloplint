export function total(prices: number[], log: (text: string) => void): number {
  // log("prices: " + prices.join(","));
  let sum = 0;
  for (const price of prices) {
    // if (price < 0) {
    //   continue;
    // }
    sum += price;
  }
  // const rounded = Math.round(sum);
  return sum;
}

/*
export function legacyTotal(prices: number[]): number {
  return prices.reduce(add, 0);
}
*/
export const version = 2;
