module Records
  Invoice = Data.define(:number, :total)

  class Receipt
  end

  def self.load(path)
    File.read(path)
  end
end
