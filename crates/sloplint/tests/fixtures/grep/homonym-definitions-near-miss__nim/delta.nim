type Delta* = object
  value: int

proc `$`*(x: Delta): string =
  "delta"

proc len*(x: Delta): int =
  x.value
