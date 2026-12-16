function Get-CommandLabel {
  switch (Get-Status) {
    ([Status]::Active) { "up" }
    ([Status]::Idle) { "down" }
    default { "other" }
  }
}
# Near-miss: the scrutinee is a computed command result, not a value, so default stays silent.
