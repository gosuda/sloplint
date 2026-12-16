function Get-JobLabel($job) {
  switch ($job) {
    { $_.Status -eq [Status]::Active } { "active" }
    { $_.Status -eq [Status]::Idle } { "idle" }
    default { "other" }
  }
}
