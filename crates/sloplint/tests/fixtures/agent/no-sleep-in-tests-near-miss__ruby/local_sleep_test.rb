require "minitest/autorun"

class LocalSleepTest < Minitest::Test
  def test_reads_local
    sleep = 0.1
    [1].each { assert_equal 0.1, sleep }
  end

  def test_reads_block_parameter
    [2].each { |sleep| assert_equal 2, sleep }
  end

  def test_asks_without_calling
    assert defined?(sleep)
  end

  def test_reads_pattern_binding
    case {sleep: 3}
    in {sleep:}
      assert_equal 3, sleep
    end
  end

  def test_reads_named_capture
    /(?<sleep>\d)/ =~ "4"
    assert_equal "4", sleep
  end

  def test_reads_quoted_pattern_binding
    case {sleep: 5}
    in {"sleep":}
      assert_equal 5, sleep
    end
  end

  def test_shorthand_reads_local
    sleep = 6
    assert_equal({sleep: 6}, {sleep:})
  end

  def test_capture_binds_inside_subject
    /(?<sleep>\d)/ =~ (sleep = "7")
    assert_equal "7", sleep
  end

  def test_false_raises
    assert_raises(TypeError) { sleep(false) }
  end

  def test_defined_checks_without_calling
    assert defined?(puts(sleep))
    assert defined?([sleep])
    assert defined?(sleep(1))
    assert defined?(1 + sleep)
    assert defined?(sleep&.to_s)
    assert defined?(defined?(sleep.to_s))
  end

  def test_sleep_setters
    self.sleep = 1
    Kernel.sleep = 2
  end
end
