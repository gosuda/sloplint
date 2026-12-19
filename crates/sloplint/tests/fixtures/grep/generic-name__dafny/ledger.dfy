module Ledger {
  export provides process, Account, Account.helper

  method process(amount: int)
  {
  }

  class Account {
    method helper(amount: int)
    {
    }
  }
}

module Wide {
  export reveals *

  method perform(amount: int)
  {
  }
}
