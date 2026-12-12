import std/[strformat, logging]

proc report*(id: int, path: string) =
  echo "id=", id
  info "x: " & path
  warn fmt"{id}: {path}"
  error &"{path}"
  stderr.writeLine(path)
