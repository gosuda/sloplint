/* eslint-disable no-undef, no-unused-vars */

export function render(items) {
  // eslint-disable-next-line no-console
  console.log(items);
  // @ts-ignore
  return items.map((item) => item.label);
}

// biome-ignore-all lint/style/noDefaultExport
export default render;
