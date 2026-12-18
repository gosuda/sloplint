let describe (c : int) : string =
  match c with
  | 0 -> "zero"
  | _ -> "other"

let label (x : int option) : string =
  match x with
  | Some n -> string_of_int n
  | None -> "none"

type single = Only

let name (s : single) : string =
  match s with
  | _ -> "only"
