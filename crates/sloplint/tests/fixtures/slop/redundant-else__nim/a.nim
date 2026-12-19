proc checkPositive(x: int): int =
  if x < 0:
    return 0
  else:
    return x * 2

proc parseStrict(raw: string): int =
  if raw.len == 0:
    raise newException(ValueError, "empty")
  else:
    return raw.len

proc findFirst(items: seq[int]): int =
  for item in items:
    if item < 0:
      break
    else:
      return item
  0

proc nested(stop: bool) =
  if stop:
    return
  else:
    block:
      let x = 2
      echo x
