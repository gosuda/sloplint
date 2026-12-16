export function render(label: string, visible: boolean, active: boolean): string {
  return visible && active ? label : "";
}

type Toggle = boolean;
export type Enabled = (Toggle);
export function active(pinned: Enabled, visible: (Toggle)): boolean {
  return pinned && visible;
}
