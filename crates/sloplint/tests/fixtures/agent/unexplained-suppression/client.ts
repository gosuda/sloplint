// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function parse(input: any): string {
  // @ts-ignore
  const name: string = input.name;
  // @ts-expect-error TS2345
  const size: number = count(name);
  /* eslint-disable no-console */
  console.log(name, size);
  // biome-ignore lint/suspicious/noExplicitAny: <explanation>
  const extra: any = input.extra;
  // prettier-ignore
  // eslint-disable-next-line no-alert
  alert(String(extra));
  return name;
}

function count(text: number): number {
  return text;
}

// @ts-nocheck
export const version = 1;
