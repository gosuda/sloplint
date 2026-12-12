import std/[macros, dynlib]

macro build*(): untyped =
  result = newStmtList(ident("fixed"))

proc load*(lib: LibHandle): pointer =
  lib.symAddr("init")

macro run*(p: static string): untyped =
  parseExpr(p)
