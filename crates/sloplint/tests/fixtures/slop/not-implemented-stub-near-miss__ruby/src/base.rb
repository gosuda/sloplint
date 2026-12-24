class Reader
  def read(path)
    raise NotImplementedError
  end

  def name
    raise NotImplementedError, "#{self.class} must define name"
  end
end

def load(entries, key)
  entries.fetch(key)
end
