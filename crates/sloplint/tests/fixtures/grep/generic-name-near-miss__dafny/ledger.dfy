module Ledger {
  export provides Credit

  method Credit(amount: int) returns (total: int)
  {
    total := amount;
  }

  method handle(amount: int)
  {
  }

  class Account {
    method manage(amount: int)
    {
    }
  }
}
