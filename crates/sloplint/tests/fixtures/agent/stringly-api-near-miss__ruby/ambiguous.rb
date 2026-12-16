module Ambiguous
  extend T::Sig

  sig { params(a: String, c: String, b: String).void }
  def out_of_order(a, b, c)
  end

  sig { params(a: String, a: String, b: String).void }
  def duplicate_key(a, b, c)
  end

  sig { params(a: String, b: String, c: String).void }
  def Other.external(a, b, c)
  end

  sig { |builder| builder.params(a: String, b: String, c: String).void }
  def block_parameter(a, b, c)
  end

  sig do
    log_contract
    params(a: String, b: String, c: String).void
  end
  def unrelated_code(a, b, c)
  end

  sig { params(a: String, b: String, c: String).overload.void }
  def marked_overload(a, b, c)
  end

  sig { params(a: Integer, b: Integer, c: Integer).void }
  # Both declarations belong to the next method.
  sig { params(a: String, b: String, c: String).void }
  def adjacent_overloads(a, b, c)
  end

  sig { params(a: String, b: ::String, c: String).void }
  def different_spellings(a, b, c)
  end
end

class Rebound
  extend T::Sig
  class << self
    def sig(&block)
      register(&block)
    end
  end
  sig { params(a: String, b: String, c: String).void }
  def hidden_dsl(a, b, c)
  end
end

module Deferred
  sig { params(a: Integer, b: Integer, c: Integer).void }
  def too_early(a, b, c)
  end
  extend T::Sig
end

module Imported
  Signature = T::Sig
  extend Signature
  sig { params(a: String, b: String, c: String).void }
  def aliased_dsl(a, b, c)
  end
end
