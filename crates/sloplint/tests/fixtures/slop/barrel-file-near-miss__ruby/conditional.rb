require_relative "billing" if enabled?

module Conditional
  Invoice = Billing::Invoice
end
