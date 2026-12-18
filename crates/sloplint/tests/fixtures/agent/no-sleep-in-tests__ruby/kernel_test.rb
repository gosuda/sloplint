require "minitest/autorun"

module FakeClock
  def self.sleep(seconds)
    seconds
  end
end

class KernelTest < Minitest::Test
  def sleep(seconds)
    FakeClock.sleep(seconds)
  end

  def test_clocks
    sleep(1)
    Kernel.sleep(1)
    ::Kernel.sleep(2)
  end
end
