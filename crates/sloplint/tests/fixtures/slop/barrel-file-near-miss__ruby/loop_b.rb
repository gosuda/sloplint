require_relative "loop_a"

module LoopB
  Invoice = LoopA::Invoice
end
