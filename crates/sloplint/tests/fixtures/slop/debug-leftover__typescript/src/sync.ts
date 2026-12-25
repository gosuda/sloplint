export function total(items: number[]): number {
  console.log("DEBUG:", items);
  console.error(`[DEBUG] ${items.length} items`);
  console.debug("debug: total");
  return items.length;
}
