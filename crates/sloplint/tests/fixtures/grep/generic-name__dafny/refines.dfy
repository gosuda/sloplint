module Journal {
  export Full provides *

  method Post(amount: int)
  {
  }
}

module Daybook refines Journal {
  method process(amount: int)
  {
  }
}

module Archive refines Daybook {
  method helper(amount: int)
  {
  }
}

module Register {
  export Base provides Open

  method Open()
  {
  }
}

module Drawer refines Register {
  export Base ... provides handle

  method handle(amount: int)
  {
  }
}

module Vaults {
  module Safe {
    export provides Seal, manage

    method Seal()

    method manage(amount: int)
  }
}

module Teller {
  import Register = Vaults.Safe

  module Till refines Register {
    method manage(amount: int)
    {
    }
  }
}
