proc renderGreeting(name: string, loud: bool) =
  echo name

proc greet*(name: string, loud: bool) =
  renderGreeting(name, loud)
