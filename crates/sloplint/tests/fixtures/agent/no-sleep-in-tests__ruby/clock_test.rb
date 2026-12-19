require "minitest/autorun"

class ClockTest < Minitest::Test
  def test_waits
    sleep(0.1)
    Kernel.sleep(0.2)
  end

  def test_polls
    sleep(delay)
  end
end
