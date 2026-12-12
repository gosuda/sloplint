type Color = enum
  red, green, blue

proc describe*(code: int, word: string, c: Color): string =
  case code
  of 1: result = "one"
  of 2..5: result = "few"
  else: result = "many"
  case word
  of "a": result = "x"
  else: result = "y"
  case c
  of red: result = "warm"
  of green, blue: result = "cool"
