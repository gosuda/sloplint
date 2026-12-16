function configure(flag: boolean): boolean {
  return !flag;
}
export const version = 1;

type Visible = boolean;
export function choose<Visible extends string>(first: Visible, next: Visible): Visible {
  return first || next;
}
