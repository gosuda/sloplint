module Counter {
  var x: int

  action init = x' = 0

  action step = x' = q::debug("x:", x + 1)

  action stepTraced = x' = q::debug("counter value after increment:", x + 1)

  action stepShort = x' = q::debug("énergie", x + 1)
  action stepLong = x' = q::debug("énergies", x + 1)
}
