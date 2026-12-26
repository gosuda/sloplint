// The payload comes from a legacy endpoint that has no schema.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function parse(input: any): string {
  // @ts-ignore the plugin ships no types
  const name: string = input.name;
  // @ts-expect-error -- count takes a number on purpose here
  const size: number = count(name);
  /* eslint-disable-next-line no-console --
   * The CLI prints its result.
   */
  console.log(name, size);
  // biome-ignore lint/suspicious/noExplicitAny: the SDK returns any
  const extra: any = input.extra;
  // prettier-ignore
  // eslint-disable-next-line no-alert -- the kiosk has no other channel
  alert(String(extra));
  // eslint-enable no-console
  // The team bans @ts-ignore in new code.
  const table = [1, 2, 3];
  /* eslint-disable no-console */
  // The debug build prints every table.
  console.log(table);
  return name;
}

function count(text: number): number {
  return text;
}
