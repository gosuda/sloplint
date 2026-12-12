import std/unittest
import ../service

test "render":
  check render("a") == "a"
