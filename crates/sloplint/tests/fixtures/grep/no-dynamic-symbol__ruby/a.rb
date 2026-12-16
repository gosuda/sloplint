def dispatch(obj, name)
  obj.send(name)
  obj.public_send(:"process_#{name}")
end
