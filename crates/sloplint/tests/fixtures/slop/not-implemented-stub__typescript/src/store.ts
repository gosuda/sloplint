export function load(key: string): string {
  throw new Error("Not implemented");
}

export const save = (key: string, value: string): void => {
  throw new Error("TODO: implement save");
};

export class Store {
  get(key: string): string {
    throw new Error("Method not implemented.");
  }
}
