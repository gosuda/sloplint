proc sleep(ms: int) =
  discard ms

proc testFakeClock() =
  sleep(50)
