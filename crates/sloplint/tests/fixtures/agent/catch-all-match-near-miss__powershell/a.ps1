function Get-Label($status) {
  switch ($status) {
    "active" { "up" }
    "idle" { "down" }
    default { "other" }
  }
}
# Near-miss: plain constants are not enum-like patterns, so default stays silent.
