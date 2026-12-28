def total(items)
  puts "total #{items.sum}"
  puts 'Debug mode is on'
  binding.local_variables.size + items.sum
end

def debug(message)
  puts "[DEBUG] #{message}"
end
