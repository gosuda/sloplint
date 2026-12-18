module type Scale = module type of struct
  let band = fun n ->
    if n >= 1 then
      if n >= 2 then
        if n >= 3 then
          if n >= 4 then
            if n >= 5 then
              5
            else 4
          else 3
        else 2
      else 1
    else 0
end
