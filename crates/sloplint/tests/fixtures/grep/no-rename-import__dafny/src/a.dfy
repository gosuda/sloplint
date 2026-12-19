module Library {
  module Queue {
    const capacity := 8
  }
}

module Sync {
  import Q = Library.Queue

  function Count(): int { Q.capacity }
}
