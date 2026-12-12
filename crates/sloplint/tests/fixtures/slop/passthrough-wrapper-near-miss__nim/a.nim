import std/macros

type Name = distinct string

proc renderGreeting(name: string, loud: bool) =
  echo name

proc render(n: Name): string =
  "name: " & string(n)

proc buildImpl(body: NimNode): NimNode =
  body

template greetNow*(name: string, loud: bool) =
  renderGreeting(name, loud)

proc greetOld*(name: string, loud: bool) {.deprecated.} =
  renderGreeting(name, loud)

converter toText*(n: Name): string =
  render(n)

macro build*(body: untyped): untyped =
  buildImpl(body)
