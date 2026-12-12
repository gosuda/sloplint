proc classify*(items: seq[int]): int =
  block scan:
    block count:
      block tally:
        for item in items:
          if item > 0:
            result += 1
