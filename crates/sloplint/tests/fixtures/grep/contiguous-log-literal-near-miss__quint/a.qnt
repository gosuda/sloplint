module Probe {
  pure def f = g("hello")
  pure def g(x: str): str = x

  var total: int
  action init = total' = 0
  action step = total' = q::debug("counter value after increment:", total + 1)
}
