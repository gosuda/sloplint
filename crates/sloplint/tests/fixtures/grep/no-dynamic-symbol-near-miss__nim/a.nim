import std/[macros, dynlib]

macro build*(): untyped =
  result = newStmtList(ident("fixed"))

proc load*(lib: LibHandle): pointer =
  lib.symAddr("init")

macro run*(): untyped =
  parseExpr("1 + 2")
