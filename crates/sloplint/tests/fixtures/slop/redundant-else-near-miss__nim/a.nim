proc classify(x: int): int =
  if x < 0:
    return -1
  elif x == 0:
    return 0
  else:
    return 1

proc pickValue(flag: bool): int =
  let chosen = if flag: 1 else: 0
  chosen

proc compileTimeBranch(): int =
  when defined(release):
    return 1
  else:
    return 2

proc regularBranch(x: int): int =
  var acc = 0
  if x > 0:
    acc = x
  else:
    acc = -x
  acc

proc scoped(stop: bool) =
  var x = 1
  if stop:
    return
  else:
    echo "inside"
    var x = 2
    echo x
  echo x

proc innerDeclarations(stop: bool) =
  if stop:
    return
  else:
    let x = 1
    echo x
  if stop:
    return
  else:
    const x = 2
    echo x
  if stop:
    return
  else:
    type X = distinct int
    echo int(X(3))
  if stop:
    return
  else:
    proc x(): int = 4
    echo x()
