type Beta* = object
  value: int

proc `$`*(x: Beta): string =
  "beta"

proc len*(x: Beta): int =
  x.value
