let f (x : int) : int =
  compute (
    match x with
    | 0 -> one
    | _ -> other
  )
let f (x : int) : int =
  compute (
    match x with
    | 0 -> one
    | 1 -> two
    | 2 -> three
    | _ -> other
  )

let total xs =
  List.fold_left ( + ) 0 [
    1;
    2;
    3;
  ]
