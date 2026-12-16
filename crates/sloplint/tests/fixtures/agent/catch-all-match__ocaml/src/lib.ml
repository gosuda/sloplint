type color = Red | Green | Blue

let describe (c : color) : string =
  match c with
  | Red -> "red"
  | Green -> "green"
  | _ -> "other"
