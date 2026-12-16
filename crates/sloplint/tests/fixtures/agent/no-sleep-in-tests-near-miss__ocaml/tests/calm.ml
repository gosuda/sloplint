let pause () =
  Lwt_unix.sleep 1.0

let instant () =
  Unix.sleep 0
