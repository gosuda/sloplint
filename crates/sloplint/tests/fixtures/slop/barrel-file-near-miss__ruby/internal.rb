require_relative "billing"

module Internal
  Invoice = Billing::Invoice
  private_constant :Invoice
end
