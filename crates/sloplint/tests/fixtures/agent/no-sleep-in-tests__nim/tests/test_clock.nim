import std/os

proc testWait() =
  sleep(50)
  os.sleep(100)
  sleep(0xB)
  sleep(0o10)
  os.sleep(0b0_1'i32)
  sleep(+1)
  os.sleep(+(0x0_1'i32))
  sleep(-(-1))
