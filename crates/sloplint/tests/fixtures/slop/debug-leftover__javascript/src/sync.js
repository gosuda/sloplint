export function total(items) {
  console.log('DEBUG:', items);
  console.warn(`<debug> ${items.length} items`);
  return items.length;
}
