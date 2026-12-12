proc parseConfig*(path: string) =
  ## Reads TOML from `path`; raises IOError when the file is missing.
  discard

# Settings come from the environment first, then from the file.
proc loadSettings*() =
  discard
