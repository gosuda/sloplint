module Probe {
  var total: int
  action bump = any {
    total' = 1,
    total' = total + 1
  }
  action step = any {
    { nondet v = Set(1).oneOf()
      total' = v },
    { nondet v = Set(2).oneOf()
      total' = v },
    { nondet v = Set(3).oneOf()
      total' = v }
  }
}
