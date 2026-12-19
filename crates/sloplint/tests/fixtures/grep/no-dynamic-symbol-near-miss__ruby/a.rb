def dispatch(obj, name)
  obj.process(name)
  obj.public_send(:process)
  obj.__send__("process")
end
