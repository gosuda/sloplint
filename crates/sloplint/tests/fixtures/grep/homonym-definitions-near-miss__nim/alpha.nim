type Alpha* = object
  value: int

proc `$`*(x: Alpha): string =
  "alpha"

proc len*(x: Alpha): int =
  x.value
