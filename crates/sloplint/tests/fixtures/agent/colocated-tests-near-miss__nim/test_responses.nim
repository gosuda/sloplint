import std/unittest
import "status.nim"

test "ready response":
  check isReady(200)
