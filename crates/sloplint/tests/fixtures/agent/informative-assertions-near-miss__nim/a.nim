import std/unittest

runnableExamples("-d:release"):
  doAssert 1 == 1

proc verify*(ok: bool, a, b: int) =
  doAssert a == b, "lengths differ"
  assert ok, "flag must be set"
  assert a > b
  check a == b
