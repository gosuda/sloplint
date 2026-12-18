function Get-State($state) {
  switch ($state) {
    ([Status]::Active) { "up" }
    default { "down" }
  }
}
# Near-miss: a single variant is not an enum-like set, so default stays silent.
