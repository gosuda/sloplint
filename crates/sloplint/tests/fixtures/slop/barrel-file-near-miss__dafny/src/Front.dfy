include "Bridge.dfy"
include "Catalog.dfy"
module Front {
  import Relay = Bridge
  import View = Catalog
  export provides View
}
