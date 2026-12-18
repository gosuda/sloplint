import std/os

proc backoff*(ms: int) =
  sleep(ms)
