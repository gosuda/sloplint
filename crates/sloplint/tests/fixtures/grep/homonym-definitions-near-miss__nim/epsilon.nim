type Epsilon* = object
  value: int

proc `$`*(x: Epsilon): string =
  "epsilon"

proc len*(x: Epsilon): int =
  x.value
