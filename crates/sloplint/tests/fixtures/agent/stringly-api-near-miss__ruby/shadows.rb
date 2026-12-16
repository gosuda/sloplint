module Lookalike
  sig { params(a: String, b: String, c: String).void }
  def no_sorbet(a, b, c)
  end
end

class CustomSignature
  extend T::Sig
  def self.sig(&block)
    register(&block)
  end
  sig { params(a: String, b: String, c: String).void }
  def local_dsl(a, b, c)
  end
end

module LocalType
  extend T::Sig
  String = Domain::Value
  sig { params(a: String, b: String, c: String).void }
  def custom_string(a, b, c)
  end
end

module LocalT
  T = Foreign::Types
  extend T::Sig
  sig { params(a: String, b: String, c: String).void }
  def foreign_dsl(a, b, c)
  end
end

module Enclosing
  extend T::Sig
  class Nested
    sig { params(a: String, b: String, c: String).void }
    def nested(a, b, c)
    end
  end
end
