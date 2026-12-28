export function total(items) {
  console.log('DEBUG:', items);
  console.warn(`<debug> ${items.length} items`);
  return items.length;
}

export function shapes(total, level) {
  console.log("DEBUG:".length);
  console.log("DEBUG:" === level);
  console.log(("DEBUG: parenthesized"));
  console.log("DEBUG: concatenated " + total);
}
