module Library {
  module Queue {
    const capacity := 8
  }
}

module Sync {
  import Library.Queue

  function Count(): int { Queue.capacity }
}
