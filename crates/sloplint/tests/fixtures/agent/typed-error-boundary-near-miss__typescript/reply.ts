type Reply<Value, Err = Error> = { ok: true; value: Value } | { ok: false; error: Err };

export function read(): Reply<Error, string> {
  return { ok: true, value: new Error("expected") };
}
