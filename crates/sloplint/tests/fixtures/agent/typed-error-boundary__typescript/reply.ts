type Reply<Err, Value = string> = { ok: true; value: Value } | { ok: false; error: Err };
type Result<T = Error, E = T> = { ok: true; value: T } | { ok: false; error: E };

export function read(): Reply<Error> {
  return { ok: false, error: new Error("missing") };
}

export function check(): Result {
  return { ok: false, error: new Error("invalid") };
}
