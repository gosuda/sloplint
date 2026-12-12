proc classify*(items: seq[int]): int =
  for item in items:
    if item > 0:
      when defined(debug):
        if item mod 2 == 0:
          result += 1
        elif item mod 3 == 0:
          result += 2
      else:
        while result < item:
          if result > 100:
            break
          result += 1
