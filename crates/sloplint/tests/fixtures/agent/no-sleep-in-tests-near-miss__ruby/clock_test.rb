require "minitest/autorun"

class ClockTest < Minitest::Test
  def test_idle_yields
    sleep(0)
    sleep(0.0)
    Kernel.sleep(0)
  end

  def test_fake_clock
    clock = FakeClock.new
    clock.sleep(5)
  end
end
