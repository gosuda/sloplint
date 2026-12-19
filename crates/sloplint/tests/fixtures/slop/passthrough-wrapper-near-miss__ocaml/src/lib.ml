let inner (x : int) (y : int) : int = x + y
let wrapper (x : int) (y : int) : int = inner y x

let invoke (combine : int -> int -> int) =
  let delegate (left : int) (right : int) = combine left right in
  delegate 1 2
