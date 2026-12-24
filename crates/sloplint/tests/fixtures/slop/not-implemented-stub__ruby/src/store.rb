def load(key)
  raise NotImplementedError
end

def save(key, value)
  # TODO: write to disk
  raise NotImplementedError, "save is not implemented yet"
end

class Store
  def flush
    raise "flush is not implemented"
  end
end
