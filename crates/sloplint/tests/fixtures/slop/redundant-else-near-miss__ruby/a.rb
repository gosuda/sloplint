def value_branch(stop)
  result = if stop
    return
  else
    compute
  end
  result
end

def decision_chain(value)
  if value < 0
    return
  elsif value.zero?
    return
  else
    consume(value)
  end
end

def falling_through(stop)
  if stop
    log("stopping")
  else
    proceed
  end
end

def empty_else(stop)
  if stop
    return
  else
  end
end

def custom_exit(stop, service)
  if stop
    service.exit
  else
    proceed
  end
end

def retrying(stop)
  if stop
    retry
  else
    proceed
  end
end

def modifier_guard(stop)
  return if stop
  proceed
end

class RecoveringWorker
  def raise(*) = nil

  def run(stop)
    if stop
      raise "invalid state"
    else
      proceed
    end
    finish
  end
end

module Cleanup
  def self.run(stop)
    if stop
      abort("cancelled")
    else
      proceed
    end
  end

  def self.abort(*) = nil
end
