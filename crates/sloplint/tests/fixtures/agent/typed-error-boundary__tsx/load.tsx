export type Lookup<T, Failure> =
  | { ok: true; value: T }
  | { ok: false; error: Failure };

export function lookup(value: string): Lookup<string, Error> {
  if (value.length === 0) return { ok: false, error: new Error("empty") };
  return { ok: true, value };
}
