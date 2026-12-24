export function load(cache: Map<string, string>, key: string): string | undefined {
  return cache.get(key);
}

export const notImplemented = (method: string): Error =>
  new Error(`${method} is not implemented`);

export function remove(key: string): never {
  throw new Error(`cannot remove ${key} from a read-only cache`);
}

export function clear(cache: Map<string, string>): void {
  cache.clear();
  console.warn("clear is not implemented for shared caches");
}
