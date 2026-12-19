import std/os

type Clock = object
  sleep: proc(ms: int)

proc testReceiver(os: Clock) =
  os.sleep(50)
  sleep(50)
