require "minitest/autorun"

class ParkTest < Minitest::Test
  def test_waiter_parks
    waiter = Thread.new { sleep }
    waiter.run
    waiter.join
  end

  def test_block_local_stays_inside
    [0.1].each { |delay| sleep = delay }
    sleep
  end

  def test_parks_before_local
    sleep
    sleep = 0.1
    assert_equal 0.1, sleep
  end
end
