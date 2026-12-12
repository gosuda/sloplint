proc verify*(ok: bool, a, b: int) =
  runnableExamples:
    let ok = true
    assert ok
  assert ok
  doAssert a == b
