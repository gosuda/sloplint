/* eslint-disable no-undef -- the host page defines the globals */

export function render(items) {
  // The debug build prints every batch.
  // eslint-disable-next-line no-console
  console.log(items);
  // @ts-ignore: the host page types the items
  return items.map((item) => item.label);
}

// biome-ignore-all lint/style/noDefaultExport: the loader needs a default export
export default render;
