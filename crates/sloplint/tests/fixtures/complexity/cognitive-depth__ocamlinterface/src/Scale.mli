module type Scale = module type of struct
  let band = fun n ->
    if n >= 1 then
      if n >= 2 then
        if n >= 3 then
          let base = if n >= 4 then 4 else 3 in
          if n >= 8 then base + 1 else base
        else 2
      else 1
    else 0
end
