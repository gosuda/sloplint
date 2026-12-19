import std/os

proc testCallback(sleep: proc(ms: int)) =
  sleep(50)
  os.sleep(50)
