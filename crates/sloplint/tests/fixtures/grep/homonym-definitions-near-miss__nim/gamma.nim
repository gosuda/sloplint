type Gamma* = object
  value: int

proc `$`*(x: Gamma): string =
  "gamma"

proc len*(x: Gamma): int =
  x.value
