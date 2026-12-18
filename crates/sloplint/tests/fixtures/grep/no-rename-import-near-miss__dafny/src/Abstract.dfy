module Contract {
  const limit := 10
}

abstract module Client {
  import Policy : Contract
  function Limit(): int { Policy.limit }
}
