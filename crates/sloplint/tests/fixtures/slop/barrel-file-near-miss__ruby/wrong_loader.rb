loader.require_relative "billing"

module WrongLoader
  Invoice = Billing::Invoice
end
