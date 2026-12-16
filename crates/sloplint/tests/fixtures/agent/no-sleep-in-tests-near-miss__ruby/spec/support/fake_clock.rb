class FakeClock
  def sleep(seconds)
    @now += seconds
  end

  def wait
    sleep(1)
  end
end
