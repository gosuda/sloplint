import std/[macros, dynlib]

macro build*(name: static string): untyped =
  result = newStmtList(ident(name))

proc load*(lib: LibHandle, sym: string): pointer =
  lib.symAddr(sym)

macro run*(code: static string): untyped =
  parseStmt(code)
