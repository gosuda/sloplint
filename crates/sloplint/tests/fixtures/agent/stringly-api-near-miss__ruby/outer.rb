module Library
  Integer = Domain::Number
  class Point
    extend T::Sig
    sig { params(x: Integer, y: Integer, z: Integer).void }
    def translate(x, y, z)
    end
  end
end

module CustomTypes
  T::Sig = Domain::Signatures
  module Credentials
    extend T::Sig
    sig { params(user: String, realm: String, label: String).void }
    def label(user, realm, label)
    end
  end
end
