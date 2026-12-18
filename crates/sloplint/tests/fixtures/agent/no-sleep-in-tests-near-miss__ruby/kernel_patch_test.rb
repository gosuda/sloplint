require "minitest/autorun"

module Kernel
  def self.sleep(seconds)
    seconds
  end
end

class KernelPatchTest < Minitest::Test
  def test_fake_clock
    Kernel.sleep(1)
    ::Kernel.sleep(2)
  end
end
