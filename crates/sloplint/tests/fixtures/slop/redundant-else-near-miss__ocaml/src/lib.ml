let stay stop =
  (if stop then (print_endline "bye") else (print_endline "go"));
  print_endline "done"

let pick c = if c then 1 else 2

let guard stop =
  (if stop then (assert false) else (print_endline "go"));
  print_endline "done"

let bare stop =
  (if stop then raise Exit);
  print_endline "done"

let go stop =
  let exit _ = print_endline "survived" in
  (if stop then exit 0 else print_endline "go");
  print_endline "done"

let log_failure failwith stop =
  (if stop then failwith "stop" else print_endline "go");
  print_endline "done"

let inner stop =
  (if stop then (let raise_notrace _ = () in raise_notrace Exit) else print_endline "go");
  print_endline "done"

let captured (invalid_arg, stop) =
  let run () =
    (if stop then invalid_arg "stop" else print_endline "go");
    print_endline "done"
  in
  run ()

let handle stop = function
  | Some raise ->
      (if stop then raise Exit else print_endline "go");
      print_endline "done"
  | None -> ()

let rec exit stop =
  (if stop then exit false else print_endline "go");
  print_endline "done"

let later stop =
  (if stop then exit false else print_endline "go");
  print_endline "done"

type handler = { failwith : string -> unit }

let punned { failwith } stop =
  (if stop then failwith "stop" else print_endline "go");
  print_endline "done"
