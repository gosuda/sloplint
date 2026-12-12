proc walk*(items: seq[int]) =
  for item in items:
    if item > 0:
      while item > 10:
        case item
        of 11:
          when defined(debug):
            try:
              discard
            except ValueError:
              discard
        else:
          discard
