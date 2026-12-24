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

export function next(queue: number[]): number | undefined {
  // throw new Error(queue.join(","));
  return queue.shift();
}

export function notify(callback: (a: number, b: number) => void): void {
  // (callback)(1, 2);
  callback(0, 0);
}
