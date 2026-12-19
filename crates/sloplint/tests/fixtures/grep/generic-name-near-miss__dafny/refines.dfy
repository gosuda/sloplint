module Tariff {
  export Base provides Quote
  export Full extends Base

  method Quote(amount: int)
}

module TariffDesk refines Tariff {
  method Quote(amount: int)
  {
  }

  method handle(amount: int)
  {
  }
}

module TariffAudit refines TariffDesk {
  method manage(amount: int)
  {
  }
}

module Billing {
  module Rates {
    export Base provides Rate

    method Rate()
  }

  module Branch {
    module Clerk refines Rates {
      method process(amount: int)
      {
      }
    }
  }
}

module Counter refines Billing.Rates {
  method perform(amount: int)
  {
  }
}

replaceable module Gateway {
  export Base provides Send

  method Send()
}

module GatewayLive replaces Gateway {
  method Send()
  {
  }

  method helper(amount: int)
  {
  }
}
