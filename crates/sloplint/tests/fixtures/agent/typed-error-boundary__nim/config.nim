type
  Config* = object
    name*: string

proc loadConfig*(path: string): Config {.raises: [CatchableError].} =
  if path.len == 0:
    raise newException(ValueError, "empty path")
  Config(name: readFile(path))
