require "sorbet-runtime"

module Routes
  extend T::Sig

  sig { params(origin: String, stop: String, destination: String).returns(String) }
  def self.itinerary(origin:, stop:, destination:)
    [origin, stop, destination].join(" via ")
  end

  def duck(a, b, c)
    [a.upcase, b.upcase, c.upcase]
  end

  def defaults(a = "", b = "", c = "")
    [a, b, c]
  end

  sig { params(a: String, b: String, c: String).void }
  def defaulted(a, b, c = "")
  end

  sig { params(a: String, b: Integer, c: String).void }
  def mixed(a, b, c)
  end

  sig { params(a: String, b: String, c: String).void }
  def variadic(a, b, *c)
  end

  sig { params(a: String, b: String, c: String, extra: Integer).void }
  def wrong_name(a, b, c, count)
  end

  sig { params(a: String, b: String, c: String, extra: Integer).void }
  def extra_type(a, b, c)
  end

  sig { params(a: String, b: String, c: String).void }
  def missing_type(a, b, c, d)
  end

  sig { params(a: Integer, b: Integer, c: Integer).void }
  sig { params(a: String, b: String, c: String).void }
  def overloaded(a, b, c)
  end

  sig { params(a: String, b: String, c: String).void }
  register_callback
  def detached(a, b, c)
  end

  trace { params(a: String, b: String, c: String).void }
  def other_block(a, b, c)
  end

  api.sig { params(a: String, b: String, c: String).void }
  def other_receiver(a, b, c)
  end

  sig { api.params(a: String, b: String, c: String).void }
  def other_params(a, b, c)
  end

  sig { params(a: String, b: T.nilable(String), c: String).void }
  def wrapped(a, b, c)
  end

  Text = String
  sig { params(a: Text, b: Text, c: Text).void }
  def alias_types(a, b, c)
  end

  sig { params(a: Vendor::String, b: Vendor::String, c: Vendor::String).void }
  def other_string(a, b, c)
  end

  private

  sig { params(a: String, b: String, c: String).void }
  def hidden(a, b, c)
  end
end
