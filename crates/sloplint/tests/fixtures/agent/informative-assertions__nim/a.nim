proc verify*(ok: bool, a, b: int) =
  assert ok
  doAssert a == b
