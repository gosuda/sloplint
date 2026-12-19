include "Catalog.dfy"
module Client {
  import opened Catalog
  function Width(): int { Size() }
}
