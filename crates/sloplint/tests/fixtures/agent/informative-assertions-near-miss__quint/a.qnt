module Probe {
  var balance: int
  pure val floor = 0

  action withdraw(amount: int): bool = all {
    amount > 0,
    balance >= amount,
    balance' = balance - amount
  }

  val solvent = balance >= floor
  run withdrawTest = (balance' = 10).then(withdraw(10)).then(all {
    assert(solvent),
    balance' = balance
  })

  pure def checkFloor(x: int): bool = assert(x == floor)
}
