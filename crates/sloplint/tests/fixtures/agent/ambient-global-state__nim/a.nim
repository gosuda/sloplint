import std/os

var counter = 0
var cache {.threadvar.}: seq[string]

proc bump*() =
  counter += 1

proc remember*(item: string) =
  cache = @[item]

proc configure*() =
  putEnv("MODE", "fast")

proc mode*(): string =
  inc counter
  getEnv("MODE")
