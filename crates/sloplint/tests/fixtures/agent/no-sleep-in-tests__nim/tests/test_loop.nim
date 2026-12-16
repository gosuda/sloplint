import std/os

proc testCallbacks(callbacks: seq[proc(ms: int)]) =
  for sleep in callbacks:
    sleep(50)
  os.sleep(50)
