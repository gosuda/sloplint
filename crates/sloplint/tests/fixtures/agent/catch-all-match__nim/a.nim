type Color = enum
  red, green, blue

proc describe*(c: Color): string =
  case c
  of red: "warm"
  of green: "cool"
  else: "other"
