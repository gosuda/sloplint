import std/os

proc testZeroYield() =
  sleep(0)
  os.sleep(-1)
  sleep(0x0)
  sleep(0o0)
  sleep(0b0)
  os.sleep(0X0_0'i32)
  sleep(0b0_0i32)
  sleep(+0)
  os.sleep(+0)
  sleep(+(0x0_0'i32))
  os.sleep((0))
  sleep(-0)
  os.sleep(-(+1))
