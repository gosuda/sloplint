proc load*(path: string) =
  try:
    discard readFile(path)
  except IOError:
    discard
  try:
    discard readFile(path)
  except OSError as e:
    echo e.msg
    raise e
