require "sorbet-runtime"

module Routes
  extend T::Sig

  sig { params(origin: String, stop: String, destination: String).returns(String) }
  def self.itinerary(origin, stop, destination)
    [origin, stop, destination].join(" via ")
  end

  sig do
    params(label: String, x: Integer, y: Integer, z: Integer, visible: T::Boolean).void
  end
  def plot(label, x, y, z, visible:)
    puts label, x, y, z if visible
  end
end
