function Get-StatusLabel($status) {
  switch ($status) {
    ([Status]::Active) { "active" }
    ([Status]::Idle) { "idle" }
    default { "other" }
  }
}
