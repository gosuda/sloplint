let wait () =
  Unix.sleep 1

let wait_thread () =
  Thread.delay 1.5

module type Retry = module type of struct
  let backoff () = Unix.sleep 1
end
