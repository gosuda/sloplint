function Get-Nested($x, $y) {
  if ($x -eq 1) {
    return "one"
  } else {
    if ($y -eq 2) {
      return "two"
    }
  }
  return "other"
}
# Near-miss: the only statement in the alternative is another if.
