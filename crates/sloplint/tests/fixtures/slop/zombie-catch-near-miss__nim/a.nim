proc load*(path: string): string =
  try:
    result = readFile(path)
  except IOError:
    result = ""
  try:
    result = readFile(path)
  except OSError:
    raise
