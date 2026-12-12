import std/[strformat, logging]

runnableExamples"-r:off":
  echo "id=", 1

proc report*(id: int, path: string) =
  echo "request failed for id ", id
  info "cannot open configuration file " & path
  warn fmt"retrying the upstream request {id}"
  error &"giving up on the upstream server {path}"
  stderr.writeLine("configuration file is missing")
  stderr.write(s = "falling back to the default configuration")
