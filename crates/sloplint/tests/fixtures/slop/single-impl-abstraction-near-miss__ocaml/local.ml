let read () =
  let module type Source = sig val read : unit -> int end in
  let module Buffer : Source = struct let read () = 1 end in
  let module Socket : Source = struct let read () = 2 end in
  Buffer.read () + Socket.read ()
