export function total(items: number[]): number {
  console.log("DEBUG:", items);
  console.error(`[DEBUG] ${items.length} items`);
  console.debug("debug: total");
  console.log(/* temporary */ "DEBUG: total", items);
  console.log(
    // temporary
    "DEBUG: total",
    items,
  );
  return items.length;
}
