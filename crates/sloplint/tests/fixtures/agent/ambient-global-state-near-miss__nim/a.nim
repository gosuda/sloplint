import std/os

let limit = 10
const name = "x"
var seen = 0

proc bump*(): int =
  var seen = 0
  seen += 1
  result = seen + limit

proc mode*(): string =
  getEnv("MODE") & name
