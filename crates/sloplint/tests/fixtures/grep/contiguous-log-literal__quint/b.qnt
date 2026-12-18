module Gauge {
  var level: int

  action init = level' = 0

  action rise = level' = q::debug(level + 1)
}
