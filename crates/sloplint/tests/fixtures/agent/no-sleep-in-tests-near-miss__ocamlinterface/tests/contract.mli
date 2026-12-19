module type Retry = module type of struct
  let backoff () = Unix.sleep 1
end
