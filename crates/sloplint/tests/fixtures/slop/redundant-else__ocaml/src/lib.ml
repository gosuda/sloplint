let decide stop =
  (if stop then (raise Exit) else (print_endline "go"));
  print_endline "done"

let fail_loudly msgs =
  (if msgs = [] then (failwith "empty") else (print_endline "ok"));
  print_endline "done"

let qualified exit stop =
  (if stop then Stdlib.exit 0 else exit 1);
  print_endline "done"

let stop_now stop =
  (if stop then exit 0 else print_endline "go");
  print_endline "done"

let check_arg stop =
  (if stop then invalid_arg "stop" else print_endline "go");
  print_endline "done"

let silent stop =
  (if stop then raise_notrace Exit else print_endline "go");
  print_endline "done"

let exit stop =
  (if stop then exit 0 else print_endline "go");
  print_endline "done"

type handler = { failwith : string -> unit }

let renamed { failwith = log } stop =
  (if stop then failwith "stop" else log "go");
  print_endline "done"
