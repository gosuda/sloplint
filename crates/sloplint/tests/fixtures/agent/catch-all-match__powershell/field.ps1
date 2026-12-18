function Get-JobLabel($job) {
  switch ($job.Status) {
    ([Status]::Active) { "active" }
    ([Status]::Idle) { "idle" }
    DEFAULT { "other" }
  }
}
