require_relative "billing"

module Mixed
  Invoice = Billing::Invoice

  def self.total(invoice)
    invoice.total
  end
end
