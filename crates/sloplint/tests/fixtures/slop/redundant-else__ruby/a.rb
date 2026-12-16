def return_early(stop)
  if stop
    return
  else
    proceed
  end
end

def raise_early(stop)
  if stop
    raise "invalid state"
  else
    proceed
  end
end

def unless_early(stop)
  unless stop
    return
  else
    proceed
  end
end

def next_early(values)
  values.each do |value|
    if value.negative?
      next
    else
      consume(value)
    end
  end
end

def abort_early(stop)
  if stop
    abort "cannot continue"
  else
    proceed
  end
end

def exit_early(stop)
  if stop
    Kernel.exit(1)
  else
    proceed
  end
end

class Worker
  def raise(*) = nil

  def self.run(stop)
    if stop
      raise "invalid state"
    else
      proceed
    end
  end

  def run(stop)
    if stop
      ::Kernel.raise "invalid state"
    else
      proceed
    end
  end
end
