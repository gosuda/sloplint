module Shadow {
  var total: int

  action init = total' = 0

  action step = {
    nondet total = Set(1, 2).oneOf()
    any {
      total' = total + 1,
      total' = total + 2,
      total' = total + 3,
      total' = total + 4,
      total' = total + 5,
      total' = total + 6,
      total' = total + 7,
      total' = total + 8,
      total' = total + 9,
      total' = total + 10,
      total' = total + 11,
      total' = total + 12,
      total' = total + 13,
      total' = total + 14,
      total' = total + 15,
      total' = total + 16
    }
  }
}
