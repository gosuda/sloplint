require "minitest/autorun"

class OmittedTest < Minitest::Test
  def test_nil_parks
    sleep(nil)
  end

  def test_shorthand_calls
    wait_for(sleep:)
  end

  def test_shorthand_hash_calls
    {sleep:}
  end

  def test_self_receiver
    self.sleep(1)
  end

  def test_capture_reads_after_match
    /(?<sleep>\d)/ =~ sleep
  end

  def test_interpolated_capture_binds_nothing
    /(?<sleep>#{1})/ =~ "1"
    sleep
  end

  def test_defined_evaluates_receiver
    assert defined?(sleep.to_s)
    assert defined?(sleep + 1)
    assert defined?([sleep.to_s])
  end
end
