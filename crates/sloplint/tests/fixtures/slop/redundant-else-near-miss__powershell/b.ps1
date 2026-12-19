function Get-Label($x) {
  if ($x -eq 1) {
    return "one"
  } elseif ($x -eq 2) {
    return "two"
  } else {
    return "other"
  }
}
# Near-miss: an elseif chain follows, so else closes the chain instead of a single exit.
